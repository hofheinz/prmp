//! Talking to the stick: commands with answers matched by sequence number,
//! and the device state, whose flags say when a received frame
//! (indication) or the result of a sent one (confirm) is waiting to be
//! read. Reading and writing the serial port happen on two threads.

use crate::proto::{self, ApsRequest, Confirm, Indication, Rx, cmd, state};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::{mpsc, oneshot, watch};

/// How long the stick has to answer a command.
/// The stick answers a command within milliseconds; one that got lost
/// should not hold up the commands behind it for long.
const COMMAND_TIMEOUT: Duration = Duration::from_millis(1500);
/// Tries when the stick has no free slot for a frame (50 ms apart).
pub const BUSY_TRIES: u32 = 40;

/// Errors from talking to the stick.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LinkError {
    /// The stick is gone: the byte stream ended or failed, or
    /// [`Link::close`] was called.
    #[error("the Zigbee stick is not connected")]
    Closed,
    /// No answer to a command within 1.5 s, or no confirm of a frame within
    /// the time the caller gave.
    #[error("the Zigbee stick did not answer")]
    Timeout,
    /// The stick refused the command; its status byte (see
    /// [`status_text`](crate::proto::status_text)).
    #[error("the Zigbee stick answered: {}", proto::status_text(*.0))]
    Status(u8),
    /// The frame was not delivered; the confirm's status (for example 0xA7: no
    /// APS acknowledgement, 0xE9: no MAC acknowledgement; see
    /// [`diag::kind`](crate::diag::kind)).
    #[error("the device did not receive it (status 0x{0:02x})")]
    Delivery(u8),
    /// An answer that does not fit the command.
    #[error("unexpected answer from the Zigbee stick")]
    Malformed,
}

/// The connection to one stick, made by [`Link::start`] and shared as
/// `Arc<Link>`. Two OS threads read and write the byte stream; everything
/// else runs as Tokio tasks, so a runtime is needed. Commands go out one at
/// a time: concurrent callers wait their turn.
pub struct Link {
    out: std::sync::mpsc::Sender<Vec<u8>>,
    seq: AtomicU8,
    request_id: AtomicU8,
    pending: Arc<Mutex<HashMap<u8, oneshot::Sender<Rx>>>>,
    confirms: Arc<Mutex<HashMap<u8, oneshot::Sender<u8>>>>,
    state: watch::Sender<u8>,
    closed: watch::Receiver<bool>,
    closed_tx: Arc<watch::Sender<bool>>,
    /// Tells the reader thread to end.
    stop: Arc<AtomicBool>,
    /// Times a frame had to wait for a free slot in the stick.
    slot_waits: Arc<std::sync::atomic::AtomicU64>,
    /// One command at a time: the stick's buffers are small.
    one: tokio::sync::Mutex<()>,
    log_frames: bool,
}

impl Drop for Link {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl Link {
    /// Start on a byte stream (the serial port, or the simulator). Received
    /// frames go to `indications`.
    pub fn start<R, W>(
        mut reader: R,
        mut writer: W,
        log_frames: bool,
        indications: mpsc::UnboundedSender<Indication>,
    ) -> Arc<Link>
    where
        R: Read + Send + 'static,
        W: Write + Send + 'static,
    {
        let (out, out_rx) = std::sync::mpsc::channel::<Vec<u8>>();
        let (rx_tx, mut rx_rx) = mpsc::unbounded_channel::<Rx>();
        let (closed_tx, closed) = watch::channel(false);
        let closed_tx = Arc::new(closed_tx);
        let stop = Arc::new(AtomicBool::new(false));
        // Writer thread.
        {
            let closed_tx = closed_tx.clone();
            std::thread::Builder::new()
                .name("zigbee-tx".into())
                .spawn(move || {
                    for bytes in out_rx {
                        if writer.write_all(&bytes).and_then(|_| writer.flush()).is_err() {
                            break;
                        }
                    }
                    let _ = closed_tx.send(true);
                })
                .expect("thread");
        }
        // Reader thread. A serial port's reads time out (0 bytes) every
        // half second, so the thread sees `stop`; 0 bytes at once, again
        // and again, is the end of the stream.
        {
            let closed_tx = closed_tx.clone();
            let stop = stop.clone();
            std::thread::Builder::new()
                .name("zigbee-rx".into())
                .spawn(move || {
                    let mut dec = proto::Decoder::default();
                    let mut buf = [0u8; 256];
                    let mut quick_zeros = 0;
                    loop {
                        if stop.load(Ordering::Relaxed) {
                            break;
                        }
                        let t = std::time::Instant::now();
                        match reader.read(&mut buf) {
                            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                            Err(_) => break,
                            Ok(0) => {
                                quick_zeros = if t.elapsed() < Duration::from_millis(50) { quick_zeros + 1 } else { 0 };
                                if quick_zeros > 20 {
                                    break;
                                }
                                if quick_zeros > 0 {
                                    std::thread::sleep(Duration::from_millis(10));
                                }
                            }
                            Ok(n) => {
                                quick_zeros = 0;
                                for &b in &buf[..n] {
                                    if let Some(f) = dec.push(b)
                                        && let Some(rx) = Rx::parse(&f)
                                        && rx_tx.send(rx).is_err()
                                    {
                                        return;
                                    }
                                }
                            }
                        }
                    }
                    let _ = closed_tx.send(true);
                })
                .expect("thread");
        }
        let (state, _) = watch::channel(0u8);
        let link = Arc::new(Link {
            out,
            seq: AtomicU8::new(1),
            request_id: AtomicU8::new(1),
            pending: Arc::default(),
            confirms: Arc::default(),
            state,
            closed,
            closed_tx,
            stop,
            slot_waits: Arc::default(),
            one: tokio::sync::Mutex::new(()),
            log_frames,
        });
        // Answers to their commands; device state to the watchers.
        {
            let l = link.clone();
            tokio::spawn(async move {
                while let Some(rx) = rx_rx.recv().await {
                    if l.log_frames {
                        tracing::info!(
                            "zigbee <- cmd 0x{:02x} seq {} status {} {:02x?}",
                            rx.command,
                            rx.seq,
                            rx.status,
                            rx.payload
                        );
                    }
                    if let Some(s) = rx.device_state() {
                        l.state.send_replace(s);
                    }
                    if rx.command == cmd::DEVICE_STATE_CHANGED || rx.command == cmd::MAC_POLL {
                        continue;
                    }
                    if let Some(p) = l.pending.lock().unwrap().remove(&rx.seq) {
                        let _ = p.send(rx);
                    }
                }
            });
        }
        // Read what the state flags announce.
        {
            let l = link.clone();
            tokio::spawn(async move {
                let mut st = l.state.subscribe();
                let mut closed = l.closed.clone();
                loop {
                    tokio::select! {
                        r = st.changed() => if r.is_err() { break },
                        _ = closed.changed() => break,
                    }
                    // Until the flags are clear: a read that failed is
                    // tried again soon, not at the next state change.
                    for _ in 0..20 {
                        l.drain(indications.clone()).await;
                        if l.is_closed() || l.state() & (state::APS_INDICATION | state::APS_CONFIRM) == 0 {
                            break;
                        }
                        tokio::time::sleep(Duration::from_millis(50)).await;
                        let _ = l.device_state().await;
                    }
                }
            });
        }
        // Ask for the state now and then, in case a change was missed:
        // every second while confirms are awaited, else every 5 seconds.
        {
            let l = Arc::downgrade(&link);
            tokio::spawn(async move {
                let mut quiet = 0;
                loop {
                    tokio::time::sleep(Duration::from_secs(1)).await;
                    let Some(l) = l.upgrade() else { break };
                    if l.is_closed() {
                        break;
                    }
                    quiet += 1;
                    if quiet >= 5 || !l.confirms.lock().unwrap().is_empty() {
                        quiet = 0;
                        let _ = l.device_state().await;
                    }
                }
            });
        }
        link
    }

    /// End the connection (the threads end within half a second).
    pub fn close(&self) {
        self.stop.store(true, Ordering::Relaxed);
        let _ = self.closed_tx.send(true);
        self.pending.lock().unwrap().clear();
    }

    /// Times a frame waited for a free slot in the stick.
    pub fn slot_waits(&self) -> u64 {
        self.slot_waits.load(Ordering::Relaxed)
    }

    /// The stick is gone or [`Link::close`] was called.
    pub fn is_closed(&self) -> bool {
        *self.closed.borrow()
    }

    /// Resolves when the stick is gone.
    pub async fn closed(&self) {
        let mut c = self.closed.clone();
        while !*c.borrow() {
            if c.changed().await.is_err() {
                return;
            }
        }
    }

    /// The last device state seen.
    pub fn state(&self) -> u8 {
        *self.state.borrow()
    }

    /// Follows the device state byte (see [`state`]) as the stick reports it.
    pub fn watch_state(&self) -> watch::Receiver<u8> {
        self.state.subscribe()
    }

    /// Read waiting indications and confirms until the flags are clear.
    async fn drain(&self, indications: mpsc::UnboundedSender<Indication>) {
        for _ in 0..64 {
            let s = self.state();
            if s & state::APS_INDICATION != 0 {
                // Flags 0x04: include both addresses of the sender if known.
                match self.cmd(cmd::APS_DATA_INDICATION, &proto::with_length(vec![0x04])).await {
                    Ok(rx) => match Indication::parse(&rx.payload) {
                        Some(i) => {
                            let _ = indications.send(i);
                        }
                        None => tracing::debug!("zigbee: indication not understood: {:02x?}", rx.payload),
                    },
                    Err(e) => {
                        tracing::debug!("zigbee: reading an indication: {e}");
                        return;
                    }
                }
            } else if s & state::APS_CONFIRM != 0 {
                match self.cmd(cmd::APS_DATA_CONFIRM, &proto::with_length(vec![])).await {
                    Ok(rx) => {
                        if let Some(c) = Confirm::parse(&rx.payload)
                            && let Some(w) = self.confirms.lock().unwrap().remove(&c.request_id)
                        {
                            let _ = w.send(c.status);
                        }
                    }
                    Err(e) => {
                        tracing::debug!("zigbee: reading a confirm: {e}");
                        return;
                    }
                }
            } else {
                return;
            }
        }
    }

    /// Send a command and wait for its answer (status checked).
    pub async fn cmd(&self, command: u8, payload: &[u8]) -> Result<Rx, LinkError> {
        if self.is_closed() {
            return Err(LinkError::Closed);
        }
        let _one = self.one.lock().await;
        let seq = self.seq.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = oneshot::channel();
        self.pending.lock().unwrap().insert(seq, tx);
        let f = proto::frame(command, seq, payload);
        if self.log_frames {
            tracing::info!("zigbee -> cmd 0x{command:02x} seq {seq} {payload:02x?}");
        }
        if self.out.send(proto::encode(&f)).is_err() {
            self.pending.lock().unwrap().remove(&seq);
            return Err(LinkError::Closed);
        }
        let r = tokio::time::timeout(COMMAND_TIMEOUT, rx).await;
        self.pending.lock().unwrap().remove(&seq);
        match r {
            Ok(Ok(rx)) if rx.command != command => Err(LinkError::Malformed),
            Ok(Ok(rx)) if rx.status != proto::SUCCESS => Err(LinkError::Status(rx.status)),
            Ok(Ok(rx)) => Ok(rx),
            Ok(Err(_)) => Err(LinkError::Closed),
            Err(_) => Err(LinkError::Timeout),
        }
    }

    /// The firmware version. Bits 8–15 name the platform (0x07: ConBee II,
    /// 0x09: ConBee III).
    pub async fn version(&self) -> Result<u32, LinkError> {
        let rx = self.cmd(cmd::VERSION, &[0, 0, 0, 0]).await?;
        let b = rx.payload.get(..4).ok_or(LinkError::Malformed)?;
        Ok(u32::from_le_bytes(b.try_into().unwrap()))
    }

    /// Asks for the device state byte: the network state in the bits of
    /// [`state::NETWORK_MASK`], plus the flags in [`state`].
    pub async fn device_state(&self) -> Result<u8, LinkError> {
        let rx = self.cmd(cmd::DEVICE_STATE, &[0, 0, 0]).await?;
        rx.payload.first().copied().ok_or(LinkError::Malformed)
    }

    /// Reads stick parameter `id` (see [`param`](crate::proto::param)).
    /// `extra` follows the ID for indexed parameters (a key or endpoint slot).
    /// Returns the value bytes, little-endian as the stick keeps them.
    pub async fn read_param(&self, id: u8, extra: &[u8]) -> Result<Vec<u8>, LinkError> {
        let rx = self.cmd(cmd::READ_PARAMETER, &proto::read_param(id, extra)).await?;
        proto::param_value(&rx.payload).map(<[u8]>::to_vec).ok_or(LinkError::Malformed)
    }

    /// Writes stick parameter `id`; `value` as the stick expects it
    /// (little-endian). Network settings (PAN, key, channel) take effect
    /// only after the network is left and started again.
    pub async fn write_param(&self, id: u8, value: &[u8]) -> Result<(), LinkError> {
        self.cmd(cmd::WRITE_PARAMETER, &proto::write_param(id, value)).await.map(|_| ())
    }

    /// Ask the stick to join (start) or leave its network.
    pub async fn change_network_state(&self, s: u8) -> Result<(), LinkError> {
        self.cmd(cmd::CHANGE_NETWORK_STATE, &[s]).await.map(|_| ())
    }

    /// Send a Zigbee frame; waits for the stick's confirm (delivery to the
    /// device with an APS acknowledgement, or just sent) up to `wait`.
    pub async fn send(&self, req: ApsRequest, wait: Duration) -> Result<(), LinkError> {
        self.send_with(req, wait, BUSY_TRIES).await
    }

    /// As [`Link::send`]; while the stick has no free slot, try `busy_tries`
    /// times, 50 ms apart.
    pub async fn send_with(&self, mut req: ApsRequest, wait: Duration, busy_tries: u32) -> Result<(), LinkError> {
        // A request ID no frame in flight has, taken under one lock (so two
        // callers cannot take the same one). With all 256 in flight, the
        // stick is as busy as if it had said so (status 2).
        let (tx, rx) = oneshot::channel();
        let id = {
            let mut confirms = self.confirms.lock().unwrap();
            let free = (0..=u8::MAX)
                .map(|_| self.request_id.fetch_add(1, Ordering::Relaxed))
                .find(|id| !confirms.contains_key(id));
            let Some(id) = free else { return Err(LinkError::Status(2)) };
            confirms.insert(id, tx);
            id
        };
        req.request_id = id;
        req.tx_options |= proto::tx::NWK_SECURITY;
        // No free slot: wait a little and try again.
        let mut tries = 0;
        let sent = loop {
            match self.cmd(cmd::APS_DATA_REQUEST, &req.payload()).await {
                Err(LinkError::Status(2)) if tries < busy_tries => {
                    tries += 1;
                    self.slot_waits.fetch_add(1, Ordering::Relaxed);
                    tokio::time::sleep(Duration::from_millis(50)).await;
                }
                r => break r,
            }
        };
        if let Err(e) = sent {
            self.confirms.lock().unwrap().remove(&id);
            return Err(e);
        }
        let r = tokio::time::timeout(wait, rx).await;
        self.confirms.lock().unwrap().remove(&id);
        match r {
            Ok(Ok(0)) => Ok(()),
            Ok(Ok(s)) => Err(LinkError::Delivery(s)),
            Ok(Err(_)) => Err(LinkError::Closed),
            Err(_) => Err(LinkError::Timeout),
        }
    }
}
