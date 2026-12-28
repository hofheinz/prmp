//! A CEC adapter opened through `/dev/cecN`.

use crate::msg::{
    BusEvent, BusState, LA_BROADCAST, LA_TV, Message, PANASONIC_CAPABILITIES, PowerStatus, key, op, pa_bytes,
    panasonic_power, vendor,
};
use crate::sys::{self, CecLogAddrs, CecMsg};
use std::fs::{File, OpenOptions};
use std::os::fd::AsRawFd;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Errors from the CEC adapter.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The device file could not be opened: its path and the reason.
    #[error("cannot open {0}: {1}")]
    Open(String, std::io::Error),
    /// A CEC ioctl failed (no CEC support, adapter gone, …).
    #[error("CEC ioctl failed: {0}")]
    Ioctl(#[from] nix::Error),
    /// We have no logical or physical address (yet): the TV is off and drops
    /// hotplug, or the cable is out.
    #[error("not connected (no valid physical address)")]
    NotConnected,
    /// Nobody acknowledged the message: no device at that logical address.
    #[error("no acknowledgement from the destination")]
    Nack,
    /// The destination did not reply within 1 s.
    #[error("no reply")]
    Timeout,
    /// The destination answered `<Feature Abort>`.
    #[error("refused by the destination (Feature Abort)")]
    FeatureAbort,
    /// Sending failed otherwise (arbitration lost, low drive, …); the kernel's
    /// `tx_status` bits.
    #[error("transmit failed (status {0:#04x})")]
    Transmit(u8),
}

/// Result with this module's [`Error`].
pub type Result<T> = std::result::Result<T, Error>;

/// Callback for bus events; runs on the CEC receive thread and must not block.
pub type EventFn = Arc<dyn Fn(BusEvent) + Send + Sync>;

struct Inner {
    file: File,
    state: Mutex<BusState>,
    stop: AtomicBool,
    /// The name the TV shows for us.
    osd_name: String,
    /// The vendor ID we answer `<Give Device Vendor ID>` with (the kernel
    /// does): none, or the TV's own where it needs that.
    vendor: AtomicU32,
}

impl Inner {
    fn fd(&self) -> i32 {
        self.file.as_raw_fd()
    }

    fn transmit_raw(&self, m: &Message, reply: Option<u8>, timeout_ms: u32) -> Result<CecMsg> {
        let bytes = m.to_bytes();
        let mut msg = CecMsg { len: bytes.len() as u32, ..Default::default() };
        msg.msg[..bytes.len()].copy_from_slice(&bytes);
        if let Some(r) = reply {
            msg.reply = r;
            msg.timeout = timeout_ms;
        }
        // SAFETY: valid fd and a properly sized, initialised struct.
        unsafe { sys::transmit(self.fd(), &mut msg) }?;
        if msg.tx_status & sys::CEC_TX_STATUS_OK == 0 {
            return Err(if msg.tx_status & sys::CEC_TX_STATUS_NACK != 0 {
                Error::Nack
            } else {
                Error::Transmit(msg.tx_status)
            });
        }
        if reply.is_some() {
            if msg.rx_status & sys::CEC_RX_STATUS_FEATURE_ABORT != 0 {
                return Err(Error::FeatureAbort);
            }
            if msg.rx_status & sys::CEC_RX_STATUS_OK == 0 {
                return Err(Error::Timeout);
            }
        }
        Ok(msg)
    }

    /// Claim a Playback logical address (again), answering vendor ID
    /// queries with `vendor`: clear whatever was set before (e.g. by
    /// cec-ctl, or by us), then claim.
    fn configure(&self, vendor_id: u32) -> Result<()> {
        let fd = self.fd();
        let mut clear = CecLogAddrs::default();
        // SAFETY: valid fd and struct.
        unsafe { sys::adap_s_log_addrs(fd, &mut clear) }?;
        let mut la = CecLogAddrs {
            cec_version: sys::CEC_OP_CEC_VERSION_1_4,
            num_log_addrs: 1,
            vendor_id,
            flags: sys::CEC_LOG_ADDRS_FL_ALLOW_RC_PASSTHRU,
            ..Default::default()
        };
        let name = self.osd_name.as_bytes();
        let n = name.len().min(14);
        la.osd_name[..n].copy_from_slice(&name[..n]);
        la.primary_device_type[0] = sys::CEC_OP_PRIM_DEVTYPE_PLAYBACK;
        la.log_addr_type[0] = sys::CEC_LOG_ADDR_TYPE_PLAYBACK;
        la.all_device_types[0] = sys::CEC_OP_ALL_DEVTYPE_PLAYBACK;
        // SAFETY: valid fd and struct.
        unsafe { sys::adap_s_log_addrs(fd, &mut la) }?;
        self.vendor.store(vendor_id, Ordering::SeqCst);
        Ok(())
    }

    /// Our logical address, if claimed and the TV gives us a physical one.
    fn me(&self) -> Option<u8> {
        let st = self.state.lock().unwrap();
        st.phys_addr.and(st.log_addr)
    }

    /// Ask the TV who made it, unless known; the answer (`<Device Vendor
    /// ID>`, broadcast) comes to the receive thread.
    fn ask_tv_vendor(&self) {
        let Some(me) = self.me() else { return };
        if self.state.lock().unwrap().tv_vendor.is_some() {
            return;
        }
        if let Err(e) = self.transmit_raw(&Message::new(me, LA_TV, op::GIVE_DEVICE_VENDOR_ID, &[]), None, 0) {
            tracing::debug!("CEC: asking the TV for its vendor: {e}");
        }
    }

    fn refresh_addresses(&self) -> Result<()> {
        let mut pa: u16 = 0;
        // SAFETY: valid fd, out-pointer to u16.
        unsafe { sys::adap_g_phys_addr(self.fd(), &mut pa) }?;
        let mut la = CecLogAddrs::default();
        // SAFETY: valid fd, out-pointer to a properly sized struct.
        unsafe { sys::adap_g_log_addrs(self.fd(), &mut la) }?;
        let mut st = self.state.lock().unwrap();
        st.phys_addr = (pa != sys::CEC_PHYS_ADDR_INVALID).then_some(pa);
        st.log_addr = (la.num_log_addrs > 0 && la.log_addr[0] != sys::CEC_LOG_ADDR_INVALID).then_some(la.log_addr[0]);
        Ok(())
    }
}

/// An opened, configured CEC adapter with a background receive thread.
///
/// The receive thread keeps the [`BusState`] up to date, answers what the
/// specification requires of a Playback device, and reports [`BusEvent`]s
/// to the [`EventFn`]. Methods may be called from any thread; they block
/// while a message is sent (up to about a second when a reply is awaited).
/// Most need our addresses and fail with [`Error::NotConnected`] without
/// them. Dropping it stops the receive thread (within half a second) and
/// closes the device.
pub struct Cec {
    inner: Arc<Inner>,
    thread: Option<JoinHandle<()>>,
}

impl Cec {
    /// Open `path` (e.g. `/dev/cec0`), claim a Playback logical address with
    /// the given OSD name, and start receiving.
    pub fn open(path: &Path, osd_name: &str, events: EventFn) -> Result<Self> {
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(path)
            .map_err(|e| Error::Open(path.display().to_string(), e))?;
        let fd = file.as_raw_fd();
        let mut caps = sys::CecCaps::default();
        // SAFETY: valid fd, out-pointer to a properly sized struct.
        unsafe { sys::adap_g_caps(fd, &mut caps) }?;
        tracing::info!(
            "CEC adapter {} ({}), caps {:#x}",
            String::from_utf8_lossy(&caps.name).trim_end_matches('\0'),
            String::from_utf8_lossy(&caps.driver).trim_end_matches('\0'),
            caps.capabilities
        );
        let mode = sys::CEC_MODE_INITIATOR | sys::CEC_MODE_EXCL_FOLLOWER;
        // SAFETY: valid fd, pointer to u32.
        unsafe { sys::s_mode(fd, &mode) }?;

        let inner = Arc::new(Inner {
            file,
            state: Mutex::new(BusState::default()),
            stop: AtomicBool::new(false),
            osd_name: osd_name.to_string(),
            vendor: AtomicU32::new(sys::CEC_VENDOR_ID_NONE),
        });
        // A Playback device; no vendor ID until the TV turns out to want one.
        inner.configure(sys::CEC_VENDOR_ID_NONE)?;
        inner.refresh_addresses()?;
        {
            let st = inner.state.lock().unwrap();
            tracing::info!(
                "CEC physical address {}, logical address {:?}",
                st.phys_addr.map(crate::msg::pa_string).unwrap_or_else(|| "invalid".into()),
                st.log_addr
            );
        }
        inner.ask_tv_vendor();
        let thread = {
            let inner = inner.clone();
            std::thread::Builder::new()
                .name("prmp-cec".into())
                .spawn(move || receive_loop(inner, events))
                .expect("spawn CEC thread")
        };
        Ok(Cec { inner, thread: Some(thread) })
    }

    /// A snapshot of what is known about the bus.
    pub fn state(&self) -> BusState {
        self.inner.state.lock().unwrap().clone()
    }

    fn me(&self) -> Result<(u8, u16)> {
        let st = self.inner.state.lock().unwrap();
        match (st.log_addr, st.phys_addr) {
            (Some(l), Some(p)) => Ok((l, p)),
            _ => Err(Error::NotConnected),
        }
    }

    /// Sends a message as it is and waits until it has been sent (or failed);
    /// no reply is awaited. Panics if the frame is longer than 16 bytes.
    pub fn transmit(&self, m: &Message) -> Result<()> {
        self.inner.transmit_raw(m, None, 0).map(|_| ())
    }

    /// Ask the TV for its power status.
    pub fn tv_power(&self) -> Result<PowerStatus> {
        let st = self.power_of(LA_TV)?;
        self.inner.state.lock().unwrap().tv_power = Some(st);
        Ok(st)
    }

    /// Ask the device at `la` for its power status.
    pub fn power_of(&self, la: u8) -> Result<PowerStatus> {
        let (me, _) = self.me()?;
        let r = self.inner.transmit_raw(
            &Message::new(me, la, op::GIVE_DEVICE_POWER_STATUS, &[]),
            Some(op::REPORT_POWER_STATUS),
            1000,
        )?;
        Ok(PowerStatus::from_byte(r.msg[2]))
    }

    /// Take the TV's power status as `st` until it says otherwise: right
    /// after it took our `<Standby>`, or was woken but reports no status.
    pub fn assume_tv(&self, st: PowerStatus) {
        self.inner.state.lock().unwrap().tv_power = Some(st);
    }

    /// Wake the TV and make us the active source.
    pub fn wake_tv(&self) -> Result<()> {
        let Ok((me, _)) = self.me() else { return self.wake_tv_unregistered() };
        self.transmit(&Message::new(me, LA_TV, op::IMAGE_VIEW_ON, &[]))?;
        self.set_active_source()
    }

    /// Without addresses (a TV in standby that drops hotplug, so the Pi
    /// has no physical address): the kernel lets an unconfigured adapter
    /// send from Unregistered to the TV, which is enough for
    /// `<Image View On>`. Once the TV is on, hotplug gives us addresses.
    pub fn wake_tv_unregistered(&self) -> Result<()> {
        self.transmit(&Message::new(LA_BROADCAST, LA_TV, op::IMAGE_VIEW_ON, &[]))
    }

    /// Whether we have a logical and physical address.
    pub fn has_address(&self) -> bool {
        self.me().is_ok()
    }

    /// Broadcast `<Active Source>` for our address.
    pub fn set_active_source(&self) -> Result<()> {
        let (me, pa) = self.me()?;
        self.transmit(&Message::new(me, LA_BROADCAST, op::ACTIVE_SOURCE, &pa_bytes(pa)))?;
        let panasonic = {
            let mut st = self.inner.state.lock().unwrap();
            st.active_source = Some(pa);
            st.last_route = Some(pa);
            let panasonic = st.tv_vendor == Some(vendor::PANASONIC);
            if panasonic {
                st.menu_by_tv = None;
            }
            panasonic
        };
        // A Panasonic TV passes the remote's keys to a device whose menu is
        // shown: say so with each start, as libcec does.
        if panasonic {
            let shown = self.inner.state.lock().unwrap().menu_shown();
            self.transmit(&Message::new(me, LA_TV, op::MENU_STATUS, &[u8::from(!shown)]))?;
        }
        Ok(())
    }

    /// Ask whoever is the active source to announce itself; the answer
    /// arrives asynchronously and updates [`Cec::state`].
    pub fn request_active_source(&self) -> Result<()> {
        let (me, _) = self.me()?;
        self.transmit(&Message::new(me, LA_BROADCAST, op::REQUEST_ACTIVE_SOURCE, &[]))
    }

    /// Put `dest` (or everything, with [`LA_BROADCAST`]) into standby.
    pub fn standby(&self, dest: u8) -> Result<()> {
        let (me, _) = self.me()?;
        self.transmit(&Message::new(me, dest, op::STANDBY, &[]))
    }

    /// Press and immediately release a remote-control key at `dest`.
    pub fn press_key(&self, dest: u8, code: u8) -> Result<()> {
        let (me, _) = self.me()?;
        self.transmit(&Message::new(me, dest, op::USER_CONTROL_PRESSED, &[code]))?;
        self.transmit(&Message::new(me, dest, op::USER_CONTROL_RELEASED, &[]))
    }

    /// Tell the TV whether we show a menu (`<Menu Status>`); while one is
    /// shown, TVs pass the remote's navigation keys on.
    pub fn set_menu(&self, active: bool) -> Result<()> {
        let (me, _) = self.me()?;
        let shown = {
            let mut st = self.inner.state.lock().unwrap();
            st.menu_active = active;
            st.menu_shown()
        };
        self.transmit(&Message::new(me, LA_TV, op::MENU_STATUS, &[u8::from(!shown)]))
    }

    /// Presses Volume Up at `dest` (usually [`LA_AUDIO_SYSTEM`](crate::LA_AUDIO_SYSTEM) or [`LA_TV`]).
    pub fn volume_up(&self, dest: u8) -> Result<()> {
        self.press_key(dest, key::VOLUME_UP)
    }

    /// Presses Volume Down at `dest`.
    pub fn volume_down(&self, dest: u8) -> Result<()> {
        self.press_key(dest, key::VOLUME_DOWN)
    }

    /// Presses Mute (a toggle) at `dest`.
    pub fn mute(&self, dest: u8) -> Result<()> {
        self.press_key(dest, key::MUTE)
    }

    /// Ask `dest` for its audio status: (volume 0–100, muted). Many
    /// devices do not answer, so callers must expect `Timeout`.
    pub fn audio_status(&self, dest: u8) -> Result<(u8, bool)> {
        let (me, _) = self.me()?;
        let r = self.inner.transmit_raw(
            &Message::new(me, dest, op::GIVE_AUDIO_STATUS, &[]),
            Some(op::REPORT_AUDIO_STATUS),
            1000,
        )?;
        let b = r.msg[2];
        Ok((b & 0x7f, b & 0x80 != 0))
    }

    /// Ask the audio system whether it plays the TV's sound (System Audio
    /// Mode).
    pub fn system_audio_mode(&self) -> Result<bool> {
        let (me, _) = self.me()?;
        let r = self.inner.transmit_raw(
            &Message::new(me, crate::LA_AUDIO_SYSTEM, op::GIVE_SYSTEM_AUDIO_MODE_STATUS, &[]),
            Some(op::SYSTEM_AUDIO_MODE_STATUS),
            1000,
        )?;
        let on = r.msg[2] != 0;
        self.inner.state.lock().unwrap().system_audio = Some(on);
        Ok(on)
    }

    /// Ask the audio system to play our sound: it comes out of standby for
    /// it, and says `<Set System Audio Mode>` when it does.
    pub fn request_system_audio(&self) -> Result<()> {
        let (me, pa) = self.me()?;
        self.transmit(&Message::new(me, crate::LA_AUDIO_SYSTEM, op::SYSTEM_AUDIO_MODE_REQUEST, &pa_bytes(pa)))
    }

    /// Is a device present at logical address `la`? (polls it)
    pub fn poll(&self, la: u8) -> bool {
        let Ok((me, _)) = self.me() else { return false };
        let m = Message { initiator: me, destination: la, opcode: None, operands: vec![] };
        self.inner.transmit_raw(&m, None, 0).is_ok()
    }
}

impl Drop for Cec {
    fn drop(&mut self) {
        self.inner.stop.store(true, Ordering::SeqCst);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// When to send a Panasonic TV the capabilities ([`PANASONIC_CAPABILITIES`])
/// unasked: a while after it came on (it is not ready at once), and after
/// we started answering as a Panasonic device. Besides, the TV may ask.
const CAPS_AFTER_POWER_ON: Duration = Duration::from_secs(4);
const CAPS_AFTER_VENDOR: Duration = Duration::from_secs(2);

/// Send the capabilities to a Panasonic TV, if it is on and we have an
/// address. `false`: not yet (no address).
fn send_capabilities(inner: &Inner) -> bool {
    let Some(me) = inner.me() else { return false };
    if inner.state.lock().unwrap().tv_power == Some(PowerStatus::Standby) {
        return true; // it went off meanwhile: next time it comes on
    }
    match inner.transmit_raw(&Message::new(me, LA_TV, op::VENDOR_COMMAND, &PANASONIC_CAPABILITIES), None, 0) {
        Ok(_) => tracing::info!("CEC: sent the Panasonic TV our capabilities (for its remote's keys)"),
        Err(e) => tracing::info!("CEC: sending the Panasonic TV our capabilities: {e}"),
    }
    // And that our menu is shown, so that it passes the keys on.
    let shown = inner.state.lock().unwrap().menu_shown();
    if let Err(e) = inner.transmit_raw(&Message::new(me, LA_TV, op::MENU_STATUS, &[u8::from(!shown)]), None, 0) {
        tracing::debug!("CEC: menu status: {e}");
    }
    true
}

/// What the receive loop does about the TV's maker: a Panasonic TV passes
/// its remote's keys (beyond the play keys) only to devices that answer as
/// Panasonic devices and send it their capabilities, as libcec does.
/// Returns when to send them.
fn on_tv_vendor(inner: &Inner, id: u32) -> Option<Instant> {
    tracing::info!("CEC: the TV's vendor ID is {id:#08x}");
    if id != vendor::PANASONIC || inner.vendor.load(Ordering::SeqCst) == vendor::PANASONIC {
        return None;
    }
    tracing::info!("CEC: a Panasonic TV (VIERA Link): answering as a Panasonic device, so that its remote's keys come");
    match inner.configure(vendor::PANASONIC) {
        Ok(()) => Some(Instant::now() + CAPS_AFTER_VENDOR),
        Err(e) => {
            tracing::warn!("CEC: answering as a Panasonic device: {e}");
            None
        }
    }
}

fn receive_loop(inner: Arc<Inner>, events: EventFn) {
    let fd = inner.fd();
    // When to send a Panasonic TV the capabilities, and how often tried
    // while we had no address.
    let mut caps_at: Option<Instant> = None;
    let mut caps_tries = 0;
    while !inner.stop.load(Ordering::SeqCst) {
        if caps_at.is_some_and(|t| Instant::now() >= t) {
            caps_tries += 1;
            caps_at = if send_capabilities(&inner) || caps_tries >= 10 {
                None
            } else {
                Some(Instant::now() + Duration::from_secs(1))
            };
        }
        let mut pfd = libc::pollfd { fd, events: libc::POLLIN | libc::POLLPRI, revents: 0 };
        // SAFETY: one valid pollfd.
        let n = unsafe { libc::poll(&mut pfd, 1, 500) };
        if n < 0 {
            let e = std::io::Error::last_os_error();
            if e.kind() != std::io::ErrorKind::Interrupted {
                tracing::warn!("CEC poll failed: {e}");
                std::thread::sleep(Duration::from_millis(500));
            }
            continue;
        }
        if n == 0 {
            continue;
        }
        if pfd.revents & libc::POLLPRI != 0 {
            let mut ev = sys::CecEvent::default();
            // SAFETY: valid fd and struct; an event is pending, so this does not block.
            if unsafe { sys::dqevent(fd, &mut ev) }.is_ok() && ev.event == sys::CEC_EVENT_STATE_CHANGE {
                // SAFETY: the kernel filled the state_change member for this event type.
                let sc = unsafe { ev.payload.state_change };
                let _ = inner.refresh_addresses();
                let pa = (sc.phys_addr != sys::CEC_PHYS_ADDR_INVALID).then_some(sc.phys_addr);
                tracing::info!("CEC state change: physical address {:?}", pa.map(crate::msg::pa_string));
                events(BusEvent::AddressChanged(pa));
                inner.ask_tv_vendor();
            }
        }
        if pfd.revents & libc::POLLIN != 0 {
            let mut msg = CecMsg { timeout: 100, ..Default::default() };
            // SAFETY: valid fd and struct.
            if unsafe { sys::receive(fd, &mut msg) }.is_err() {
                continue;
            }
            let Some(m) = Message::from_bytes(&msg.msg[..(msg.len as usize).min(16)]) else { continue };
            tracing::debug!("CEC rx {:02x?}", &msg.msg[..msg.len as usize]);
            let (replies, evs) = {
                let mut st = inner.state.lock().unwrap();
                let before = st.system_audio;
                let done = st.handle(&m);
                match st.system_audio {
                    now if now == before => {}
                    Some(true) => tracing::info!("CEC: the soundbar plays the TV's sound"),
                    _ => tracing::info!("CEC: the soundbar no longer plays the TV's sound"),
                }
                done
            };
            for r in replies {
                if let Err(e) = inner.transmit_raw(&r, None, 0) {
                    tracing::debug!("CEC reply failed: {e}");
                }
            }
            for e in evs {
                if let BusEvent::TvVendor(id) = e
                    && let Some(at) = on_tv_vendor(&inner, id)
                {
                    (caps_at, caps_tries) = (Some(at), 0);
                }
                events(e);
            }
            // A Panasonic TV that just came on gets them once it is ready
            // (also when this message told us its maker).
            if inner.vendor.load(Ordering::SeqCst) == vendor::PANASONIC {
                match panasonic_power(&m) {
                    Some(true) => (caps_at, caps_tries) = (Some(Instant::now() + CAPS_AFTER_POWER_ON), 0),
                    Some(false) => caps_at = None,
                    None => {}
                }
            }
        }
    }
}
