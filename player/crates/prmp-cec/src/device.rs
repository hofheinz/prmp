//! A CEC adapter opened through `/dev/cecN`.

use crate::msg::{BusEvent, BusState, LA_BROADCAST, LA_TV, Message, PowerStatus, key, op, pa_bytes};
use crate::sys::{self, CecLogAddrs, CecMsg};
use std::fs::{File, OpenOptions};
use std::os::fd::AsRawFd;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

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

        // (Re)configure logical addresses: clear whatever was set before
        // (e.g. by cec-ctl), then claim a Playback device.
        let mut clear = CecLogAddrs::default();
        // SAFETY: valid fd and struct.
        unsafe { sys::adap_s_log_addrs(fd, &mut clear) }?;
        let mut la = CecLogAddrs {
            cec_version: sys::CEC_OP_CEC_VERSION_1_4,
            num_log_addrs: 1,
            vendor_id: sys::CEC_VENDOR_ID_NONE,
            flags: sys::CEC_LOG_ADDRS_FL_ALLOW_RC_PASSTHRU,
            ..Default::default()
        };
        let name = osd_name.as_bytes();
        let n = name.len().min(14);
        la.osd_name[..n].copy_from_slice(&name[..n]);
        la.primary_device_type[0] = sys::CEC_OP_PRIM_DEVTYPE_PLAYBACK;
        la.log_addr_type[0] = sys::CEC_LOG_ADDR_TYPE_PLAYBACK;
        la.all_device_types[0] = sys::CEC_OP_ALL_DEVTYPE_PLAYBACK;
        // SAFETY: valid fd and struct.
        unsafe { sys::adap_s_log_addrs(fd, &mut la) }?;

        let inner = Arc::new(Inner { file, state: Mutex::new(BusState::default()), stop: AtomicBool::new(false) });
        inner.refresh_addresses()?;
        {
            let st = inner.state.lock().unwrap();
            tracing::info!(
                "CEC physical address {}, logical address {:?}",
                st.phys_addr.map(crate::msg::pa_string).unwrap_or_else(|| "invalid".into()),
                st.log_addr
            );
        }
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
        let (me, _) = self.me()?;
        let r = self.inner.transmit_raw(
            &Message::new(me, LA_TV, op::GIVE_DEVICE_POWER_STATUS, &[]),
            Some(op::REPORT_POWER_STATUS),
            1000,
        )?;
        let st = PowerStatus::from_byte(r.msg[2]);
        self.inner.state.lock().unwrap().tv_power = Some(st);
        Ok(st)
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
        let mut st = self.inner.state.lock().unwrap();
        st.active_source = Some(pa);
        st.last_route = Some(pa);
        Ok(())
    }

    /// Tell the TV we no longer have anything to show.
    pub fn set_inactive_source(&self) -> Result<()> {
        let (me, pa) = self.me()?;
        self.transmit(&Message::new(me, LA_TV, op::INACTIVE_SOURCE, &pa_bytes(pa)))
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
        self.inner.state.lock().unwrap().menu_active = active;
        self.transmit(&Message::new(me, LA_TV, op::MENU_STATUS, &[u8::from(!active)]))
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

    /// Ask `dest` for its audio status: (volume 0–100, muted). The soundbar
    /// tested did not answer this in the M0 test, so callers must expect `Timeout`.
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

fn receive_loop(inner: Arc<Inner>, events: EventFn) {
    let fd = inner.fd();
    while !inner.stop.load(Ordering::SeqCst) {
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
            let (replies, evs) = inner.state.lock().unwrap().handle(&m);
            for r in replies {
                if let Err(e) = inner.transmit_raw(&r, None, 0) {
                    tracing::debug!("CEC reply failed: {e}");
                }
            }
            for e in evs {
                events(e);
            }
        }
    }
}
