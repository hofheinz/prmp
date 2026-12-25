//! `prmp-bluetooth`: keeps a Bluetooth remote control's connection through
//! short breaks in reception.
//!
//! A remote control saves power by answering only now and then, and asks for
//! a time after which the connection counts as lost. Some ask for so little
//! that a hand held around them for a few seconds is enough; and some of
//! them do not call the player again after such a loss until they are paired
//! anew. This program waits until a device has set the times of its
//! connection and then raises that one time, for devices that rest between
//! answers, to 32 s, the most Bluetooth allows.
//!
//! When Bluetooth is about to be switched off (the player restarts, say), it
//! says goodbye to the devices first (signal `SIGUSR1`). The kernel does so
//! too, but switches off without waiting; a device that rests then misses it,
//! takes the connection for lost and may not call again either.
//!
//! It uses the kernel's management interface for Bluetooth, as BlueZ does.
//! That takes root to open; the program gives up all rights right after.
//! Linux changes a running connection this way since 6.11.

use std::collections::{HashMap, HashSet};
use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::path::Path;
use std::time::{Duration, Instant};

use anyhow::{Context, bail};

/// The longest supervision timeout Bluetooth allows, in steps of 10 ms.
const LONGEST: u16 = 3200;
/// How many answers in a row a device must be able to miss; with fewer, its
/// timeout is raised.
const MISSES: u32 = 10;
/// How long after a device's request to raise its timeout: the kernel may
/// announce the request before it is carried out.
const WAIT: Duration = Duration::from_secs(2);
/// How often to raise the timeout in one connection. A device that asks for
/// its own again each time gets it.
const TRIES: u32 = 3;
/// How long to wait for the devices to hear a goodbye. They answer within
/// the time they rest, which is about a second.
const GOODBYE: Duration = Duration::from_secs(3);

// Linux: include/net/bluetooth/{bluetooth,hci,mgmt}.h
const BTPROTO_HCI: libc::c_int = 1;
const HCI_DEV_NONE: u16 = 0xffff;
const HCI_CHANNEL_CONTROL: u16 = 3;
const MGMT_OP_READ_INDEX_LIST: u16 = 0x0003;
const MGMT_OP_DISCONNECT: u16 = 0x0014;
const MGMT_OP_GET_CONNECTIONS: u16 = 0x0015;
const MGMT_OP_REMOVE_DEVICE: u16 = 0x0034;
const MGMT_OP_LOAD_CONN_PARAM: u16 = 0x0035;
const MGMT_EV_CMD_COMPLETE: u16 = 0x0001;
const MGMT_EV_CMD_STATUS: u16 = 0x0002;
const MGMT_EV_DEVICE_CONNECTED: u16 = 0x000b;
const MGMT_EV_DEVICE_DISCONNECTED: u16 = 0x000c;
const MGMT_EV_NEW_CONN_PARAM: u16 = 0x001c;
/// The address type of devices with classic Bluetooth, which do not rest.
const BDADDR_BREDR: u8 = 0;

/// A device: the adapter's number, its address and the address' type.
type Device = (u16, [u8; 7]);

/// The times of a connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Times {
    /// How often the two may talk, in steps of 1.25 ms.
    min: u16,
    max: u16,
    /// How many of these occasions the device may let pass.
    latency: u16,
    /// Without an answer for so long, the connection is lost (10 ms steps).
    timeout: u16,
}

impl Times {
    /// How long the device may rest between two answers.
    fn rest_ms(&self) -> u32 {
        (1 + u32::from(self.latency)) * u32::from(self.max) * 5 / 4
    }

    /// The times with a longer timeout, if the device rests so long that a
    /// few missed answers end the connection.
    fn longer(&self) -> Option<Times> {
        let timeout_ms = u32::from(self.timeout) * 10;
        (self.timeout < LONGEST && self.latency > 0 && self.rest_ms() * MISSES > timeout_ms)
            .then_some(Times { timeout: LONGEST, ..*self })
    }
}

/// What the kernel tells that matters here.
#[derive(Debug, PartialEq, Eq)]
enum Event {
    /// The adapters there are.
    Adapters(Vec<u16>),
    /// The devices connected already.
    Connections(Vec<Device>),
    Connected(Device),
    Disconnected(Device),
    /// The device has set the times of its connection.
    Times(Device, Times),
    /// The kernel refused a change, with this status.
    Refused(u8),
}

fn u16_at(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?))
}

/// One message of the management interface; `None` for all others.
fn event(msg: &[u8]) -> Option<Event> {
    let (code, index, len) = (u16_at(msg, 0)?, u16_at(msg, 2)?, u16_at(msg, 4)?);
    let b = msg.get(6..6 + usize::from(len))?;
    let device = || Some((index, b.get(..7)?.try_into().ok()?));
    match code {
        MGMT_EV_DEVICE_CONNECTED => Some(Event::Connected(device()?)),
        MGMT_EV_DEVICE_DISCONNECTED => Some(Event::Disconnected(device()?)),
        MGMT_EV_NEW_CONN_PARAM => {
            // Byte 7 says whether the kernel knows the device; it changes
            // the connections of those only.
            if *b.get(7)? == 0 {
                return None;
            }
            let t = Times { min: u16_at(b, 8)?, max: u16_at(b, 10)?, latency: u16_at(b, 12)?, timeout: u16_at(b, 14)? };
            Some(Event::Times(device()?, t))
        }
        MGMT_EV_CMD_COMPLETE if *b.get(2)? == 0 && u16_at(b, 0)? == MGMT_OP_READ_INDEX_LIST => {
            let list = b.get(5..5 + 2 * usize::from(u16_at(b, 3)?))?;
            Some(Event::Adapters(list.as_chunks().0.iter().map(|c| u16::from_le_bytes(*c)).collect()))
        }
        MGMT_EV_CMD_COMPLETE if *b.get(2)? == 0 && u16_at(b, 0)? == MGMT_OP_GET_CONNECTIONS => {
            let list = b.get(5..5 + 7 * usize::from(u16_at(b, 3)?))?;
            Some(Event::Connections(list.as_chunks().0.iter().map(|c| (index, *c)).collect()))
        }
        MGMT_EV_CMD_COMPLETE | MGMT_EV_CMD_STATUS if u16_at(b, 0)? == MGMT_OP_LOAD_CONN_PARAM => {
            let status = *b.get(2)?;
            (status != 0).then_some(Event::Refused(status))
        }
        _ => None,
    }
}

/// A message for the kernel.
fn command(op: u16, index: u16, body: &[u8]) -> Vec<u8> {
    let mut b = Vec::with_capacity(6 + body.len());
    for v in [op, index, body.len() as u16] {
        b.extend(v.to_le_bytes());
    }
    b.extend(body);
    b
}

/// The message that sets the times of a device's connection. With a single
/// device in it, the kernel leaves the others alone and changes a
/// connection that is up.
fn set_times((index, address): Device, t: Times) -> Vec<u8> {
    let mut b = vec![1, 0];
    b.extend(address);
    for v in [t.min, t.max, t.latency, t.timeout] {
        b.extend(v.to_le_bytes());
    }
    command(MGMT_OP_LOAD_CONN_PARAM, index, &b)
}

/// Whether a device may rest between answers: only with Bluetooth LE.
fn rests(d: &Device) -> bool {
    d.1[6] != BDADDR_BREDR
}

/// The end of a device's address, enough to tell devices apart.
fn name(d: &Device) -> String {
    format!("device ..:{:02X}:{:02X}", d.1[1], d.1[0])
}

/// The times in a device's file of BlueZ's.
fn stored(text: &str) -> Option<Times> {
    let part = text.split("[ConnectionParameters]").nth(1)?;
    let part = part.split("\n[").next()?;
    let value =
        |key: &str| part.lines().find_map(|l| l.strip_prefix(key)?.strip_prefix('=')?.trim().parse::<u16>().ok());
    Some(Times {
        min: value("MinInterval")?,
        max: value("MaxInterval")?,
        latency: value("Latency")?,
        timeout: value("Timeout")?,
    })
}

/// The times devices asked for last, by address, from BlueZ's files
/// (`<adapter>/<device>/info`). A device that connected before this program
/// started has asked already, and the kernel does not tell it again.
fn all_stored(dir: &Path) -> HashMap<[u8; 6], Times> {
    let sub = |d: &Path| std::fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path()).collect::<Vec<_>>();
    let mut all = HashMap::new();
    for device in sub(dir).iter().flat_map(|adapter| sub(adapter)) {
        let name = device.file_name().and_then(|n| n.to_str()).unwrap_or_default();
        let bytes: Vec<u8> = name.split(':').rev().filter_map(|b| u8::from_str_radix(b, 16).ok()).collect();
        let Ok(address) = <[u8; 6]>::try_from(bytes) else { continue };
        if let Some(t) = std::fs::read_to_string(device.join("info")).ok().as_deref().and_then(stored) {
            all.insert(address, t);
        }
    }
    all
}

/// What is to be done, and when.
#[derive(Default)]
struct Plan {
    /// What BlueZ had stored when this program started.
    stored: HashMap<[u8; 6], Times>,
    due: HashMap<Device, (Instant, Times)>,
    /// How often the timeout was raised in the present connection.
    raised: HashMap<Device, u32>,
    /// The devices connected now that may rest.
    connected: HashSet<Device>,
}

impl Plan {
    fn take(&mut self, e: Event, now: Instant) {
        match e {
            Event::Adapters(_) => {}
            Event::Connections(list) => {
                for d in list.into_iter().filter(rests) {
                    self.connected.insert(d);
                    let address: [u8; 6] = std::array::from_fn(|i| d.1[i]);
                    if let Some(t) = self.stored.get(&address).copied()
                        && !self.due.contains_key(&d)
                    {
                        self.take(Event::Times(d, t), now);
                    }
                }
            }
            Event::Connected(d) => {
                self.due.remove(&d);
                self.raised.remove(&d);
                if rests(&d) {
                    self.connected.insert(d);
                }
            }
            Event::Disconnected(d) => {
                self.due.remove(&d);
                self.connected.remove(&d);
            }
            Event::Times(d, t) => match t.longer() {
                Some(t) if self.raised.get(&d).copied().unwrap_or(0) < TRIES => {
                    self.due.insert(d, (now + WAIT, t));
                }
                _ => {
                    self.due.remove(&d);
                }
            },
            Event::Refused(status) => println!("the kernel did not change the connection (status {status})"),
        }
    }

    /// The changes to make now.
    fn now(&mut self, now: Instant) -> Vec<(Device, Times)> {
        let v: Vec<_> = self.due.iter().filter(|(_, (at, _))| *at <= now).map(|(d, (_, t))| (*d, *t)).collect();
        for (d, _) in &v {
            self.due.remove(d);
            *self.raised.entry(*d).or_default() += 1;
        }
        v
    }

    fn next(&self) -> Option<Instant> {
        self.due.values().map(|(at, _)| *at).min()
    }
}

/// The kernel's management interface for Bluetooth.
fn open() -> anyhow::Result<OwnedFd> {
    // SAFETY: plain system calls; the address is a valid sockaddr_hci
    // (three 16-bit numbers) of the size given.
    unsafe {
        let fd = libc::socket(libc::AF_BLUETOOTH, libc::SOCK_RAW | libc::SOCK_CLOEXEC, BTPROTO_HCI);
        if fd < 0 {
            return Err(io::Error::last_os_error()).context("this kernel has no Bluetooth");
        }
        let fd = OwnedFd::from_raw_fd(fd);
        let address: [u16; 3] = [libc::AF_BLUETOOTH as u16, HCI_DEV_NONE, HCI_CHANNEL_CONTROL];
        let len = std::mem::size_of_val(&address) as libc::socklen_t;
        if libc::bind(fd.as_raw_fd(), address.as_ptr().cast(), len) != 0 {
            return Err(io::Error::last_os_error()).context("cannot open the kernel's Bluetooth management");
        }
        Ok(fd)
    }
}

/// Go on as the user `nobody`, for good.
fn give_up_rights() -> anyhow::Result<()> {
    const NOBODY: libc::uid_t = 65534;
    // SAFETY: plain system calls; no other thread runs.
    unsafe {
        if libc::geteuid() != 0 {
            bail!("start this as root: without, the kernel tells nothing of connections");
        }
        if libc::setgroups(0, std::ptr::null()) != 0
            || libc::setgid(NOBODY) != 0
            || libc::setuid(NOBODY) != 0
            || libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) != 0
        {
            return Err(io::Error::last_os_error()).context("cannot give up root's rights");
        }
    }
    Ok(())
}

/// The signal to say goodbye (`SIGUSR1`), as a file to wait for.
fn goodbye_signal() -> io::Result<OwnedFd> {
    // SAFETY: plain system calls; the set is made by sigemptyset.
    unsafe {
        let mut set = std::mem::zeroed();
        libc::sigemptyset(&mut set);
        libc::sigaddset(&mut set, libc::SIGUSR1);
        if libc::sigprocmask(libc::SIG_BLOCK, &set, std::ptr::null_mut()) != 0 {
            return Err(io::Error::last_os_error());
        }
        let fd = libc::signalfd(-1, &set, libc::SFD_CLOEXEC);
        if fd < 0 { Err(io::Error::last_os_error()) } else { Ok(OwnedFd::from_raw_fd(fd)) }
    }
}

/// Why the waiting has ended.
enum Woken {
    Message(Vec<u8>),
    Goodbye,
    Time,
}

/// Wait for the next message or the signal, until `until` at most.
fn wait(fd: &OwnedFd, signal: Option<&OwnedFd>, until: Option<Instant>) -> io::Result<Woken> {
    let ms = until.map_or(-1, |t| {
        let left = t.saturating_duration_since(Instant::now());
        left.as_millis().min(60_000) as libc::c_int + 1
    });
    // poll leaves out negative numbers.
    let fds = [fd.as_raw_fd(), signal.map_or(-1, |s| s.as_raw_fd())];
    let mut p = fds.map(|fd| libc::pollfd { fd, events: libc::POLLIN, revents: 0 });
    let mut buf = vec![0u8; 2048];
    // SAFETY: valid pollfds, and a buffer of the length given.
    let n = unsafe {
        match libc::poll(p.as_mut_ptr(), p.len() as libc::nfds_t, ms) {
            0 => return Ok(Woken::Time),
            n if n < 0 => n as isize,
            _ if p[1].revents != 0 => return Ok(Woken::Goodbye),
            _ => libc::read(fd.as_raw_fd(), buf.as_mut_ptr().cast(), buf.len()),
        }
    };
    if n < 0 {
        let e = io::Error::last_os_error();
        return if e.kind() == io::ErrorKind::Interrupted { Ok(Woken::Time) } else { Err(e) };
    }
    buf.truncate(n as usize);
    Ok(Woken::Message(buf))
}

fn send(fd: &OwnedFd, msg: &[u8]) -> io::Result<()> {
    // SAFETY: the buffer is valid for the length given.
    let n = unsafe { libc::write(fd.as_raw_fd(), msg.as_ptr().cast(), msg.len()) };
    if n < 0 { Err(io::Error::last_os_error()) } else { Ok(()) }
}

/// End the connections in a way the devices notice, and wait until they
/// have. The kernel is told first not to connect them again by itself: they
/// call at once. BlueZ tells it about them anew when it starts.
fn say_goodbye(fd: &OwnedFd, plan: &mut Plan) -> anyhow::Result<()> {
    let until = Instant::now() + GOODBYE;
    let all = plan.connected.clone();
    for (index, address) in &all {
        send(fd, &command(MGMT_OP_REMOVE_DEVICE, *index, address))?;
        send(fd, &command(MGMT_OP_DISCONNECT, *index, address))?;
    }
    while !plan.connected.is_empty() && Instant::now() < until {
        if let Woken::Message(m) = wait(fd, None, Some(until))?
            && let Some(e) = event(&m)
        {
            plan.take(e, Instant::now());
        }
    }
    for d in &all {
        let heard = if plan.connected.contains(d) { "has not answered to" } else { "has heard" };
        println!("{} {heard} the goodbye", name(d));
    }
    Ok(())
}

fn main() -> anyhow::Result<()> {
    if std::env::args().len() > 1 {
        println!("prmp-bluetooth {}", env!("CARGO_PKG_VERSION"));
        println!(
            "Keeps a Bluetooth remote control's connection through short breaks. Takes no options; start it as root."
        );
        return Ok(());
    }
    let fd = open()?;
    let signal = goodbye_signal().context("cannot wait for signals")?;
    let mut plan = Plan { stored: all_stored(Path::new("/var/lib/bluetooth")), ..Plan::default() };
    give_up_rights()?;
    println!("prmp-bluetooth {} waits for connections", env!("CARGO_PKG_VERSION"));
    send(&fd, &command(MGMT_OP_READ_INDEX_LIST, HCI_DEV_NONE, &[]))?;
    loop {
        let e = match wait(&fd, Some(&signal), plan.next()).context("the kernel's Bluetooth management ended")? {
            Woken::Message(m) => event(&m),
            Woken::Goodbye => return say_goodbye(&fd, &mut plan),
            Woken::Time => None,
        };
        if let Some(Event::Adapters(list)) = &e {
            for index in list {
                send(&fd, &command(MGMT_OP_GET_CONNECTIONS, *index, &[]))?;
            }
        }
        if let Some(e) = e {
            plan.take(e, Instant::now());
        }
        for (d, t) in plan.now(Instant::now()) {
            println!(
                "{} rests up to {} ms between answers: its connection now ends after {} s without one",
                name(&d),
                t.rest_ms(),
                t.timeout / 100
            );
            if let Err(e) = send(&fd, &set_times(d, t)) {
                println!("cannot change the connection: {e}");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const D: Device = (0, [0x40, 0xa1, 3, 2, 1, 0xc0, 1]);
    const REMOTE: Times = Times { min: 8, max: 8, latency: 99, timeout: 400 };

    fn message(code: u16, body: &[u8]) -> Vec<u8> {
        let mut m = Vec::new();
        for v in [code, 0, body.len() as u16] {
            m.extend(v.to_le_bytes());
        }
        m.extend(body);
        m
    }

    fn times_message(known: u8, t: Times) -> Vec<u8> {
        let mut b = D.1.to_vec();
        b.push(known);
        for v in [t.min, t.max, t.latency, t.timeout] {
            b.extend(v.to_le_bytes());
        }
        message(MGMT_EV_NEW_CONN_PARAM, &b)
    }

    #[test]
    fn devices_that_rest_get_the_longest_timeout() {
        assert_eq!(REMOTE.rest_ms(), 1000);
        assert_eq!(REMOTE.longer(), Some(Times { timeout: LONGEST, ..REMOTE }));
        // Enough answers can be missed already, or it never rests.
        assert_eq!(Times { timeout: 2000, ..REMOTE }.longer(), None);
        assert_eq!(Times { timeout: LONGEST, ..REMOTE }.longer(), None);
        assert_eq!(Times { min: 24, max: 40, latency: 0, timeout: 42 }.longer(), None);
    }

    #[test]
    fn messages() {
        assert_eq!(event(&times_message(1, REMOTE)), Some(Event::Times(D, REMOTE)));
        assert_eq!(event(&times_message(0, REMOTE)), None, "not a device the kernel knows");
        let mut connected = D.1.to_vec();
        connected.extend([0; 6]);
        assert_eq!(event(&message(MGMT_EV_DEVICE_CONNECTED, &connected)), Some(Event::Connected(D)));
        assert_eq!(event(&message(MGMT_EV_CMD_STATUS, &[0x35, 0, 0x0b])), Some(Event::Refused(0x0b)));
        assert_eq!(event(&message(MGMT_EV_CMD_COMPLETE, &[0x35, 0, 0])), None);
        assert_eq!(event(&message(MGMT_EV_CMD_STATUS, &[0x05, 0, 0x0b])), None, "another program's");
        for n in 0..times_message(1, REMOTE).len() {
            assert_eq!(event(&times_message(1, REMOTE)[..n]), None, "cut short");
        }
        assert_eq!(event(&message(MGMT_EV_DEVICE_DISCONNECTED, &connected)), Some(Event::Disconnected(D)));
        assert_eq!(
            event(&message(MGMT_EV_CMD_COMPLETE, &[3, 0, 0, 2, 0, 0, 0, 1, 0])),
            Some(Event::Adapters(vec![0, 1]))
        );
        assert_eq!(event(&message(MGMT_EV_CMD_COMPLETE, &[3, 0, 0, 3, 0, 0, 0, 1, 0])), None, "fewer than it says");
        let mut list = vec![0x15, 0, 0, 1, 0];
        list.extend(D.1);
        assert_eq!(event(&message(MGMT_EV_CMD_COMPLETE, &list)), Some(Event::Connections(vec![D])));
        assert_eq!(event(&message(MGMT_EV_CMD_COMPLETE, &[0x15, 0, 0x0f])), None, "the adapter is off");
        assert_eq!(command(MGMT_OP_DISCONNECT, 1, &D.1), [0x14, 0, 1, 0, 7, 0, 0x40, 0xa1, 3, 2, 1, 0xc0, 1]);
        assert_eq!(
            set_times(D, REMOTE),
            [0x35, 0, 0, 0, 17, 0, 1, 0, 0x40, 0xa1, 3, 2, 1, 0xc0, 1, 8, 0, 8, 0, 99, 0, 0x90, 1]
        );
    }

    #[test]
    fn times_a_device_asked_for_before() {
        let info = "[General]\nName=Remote\n\n[ConnectionParameters]\nMinInterval=8\nMaxInterval=8\nLatency=99\nTimeout=400\n\n[Other]\nTimeout=1\n";
        assert_eq!(stored(info), Some(REMOTE));
        assert_eq!(stored("[General]\nTimeout=400\n"), None);
        assert_eq!(stored(&info.replace("Latency=99\n", "")), None);

        let dir = std::env::temp_dir().join(format!("prmp-bluetooth-{}", std::process::id()));
        let device = dir.join("00:11:22:33:44:55/C0:01:02:03:A1:40");
        std::fs::create_dir_all(&device).unwrap();
        std::fs::create_dir_all(dir.join("00:11:22:33:44:55/cache")).unwrap();
        std::fs::write(device.join("info"), info).unwrap();
        let all = all_stored(&dir);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(all, HashMap::from([([0x40, 0xa1, 3, 2, 1, 0xc0], REMOTE)]));
        assert!(all_stored(Path::new("/nonexistent")).is_empty());

        // It counts for a device that is connected already.
        let (mut p, t) = (Plan { stored: all, ..Plan::default() }, Instant::now());
        p.take(Event::Connections(vec![D]), t);
        assert_eq!(p.now(t + WAIT), [(D, Times { timeout: LONGEST, ..REMOTE })]);
    }

    #[test]
    fn who_is_connected() {
        const CLASSIC: Device = (0, [1, 2, 3, 4, 5, 6, BDADDR_BREDR]);
        let (mut p, t) = (Plan::default(), Instant::now());
        p.take(Event::Connections(vec![D, CLASSIC]), t);
        p.take(Event::Connected(CLASSIC), t);
        assert_eq!(p.connected, HashSet::from([D]));
        p.take(Event::Times(D, REMOTE), t);
        p.take(Event::Disconnected(D), t);
        assert!(p.connected.is_empty());
        assert_eq!(p.next(), None, "nothing to change any more");
    }

    #[test]
    fn a_device_that_insists_gets_its_way() {
        let (mut p, mut t) = (Plan::default(), Instant::now());
        p.take(Event::Connected(D), t);
        for _ in 0..TRIES {
            p.take(Event::Times(D, REMOTE), t);
            assert!(p.now(t).is_empty(), "not at once");
            t += WAIT;
            assert_eq!(p.now(t), [(D, Times { timeout: LONGEST, ..REMOTE })]);
            assert_eq!(p.next(), None);
        }
        p.take(Event::Times(D, REMOTE), t);
        assert_eq!(p.next(), None);
        // A new connection starts afresh.
        p.take(Event::Connected(D), t);
        p.take(Event::Times(D, REMOTE), t);
        assert_eq!(p.next(), Some(t + WAIT));
    }
}
