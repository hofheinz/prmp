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
//! `prmp-bluetooth goodbye` ends the connections in a way the devices notice,
//! for the moment before Bluetooth is switched off (the player restarts,
//! say). The kernel says goodbye too, but switches off without waiting; a
//! device that rests then misses it, takes the connection for lost and may
//! not call again either. The goodbye also gives a device the time back it
//! asked for: with the long one, a remote control heard the goodbye and still
//! did not call again.
//!
//! It uses the kernel's management interface for Bluetooth, as BlueZ does.
//! That takes root to open; the program gives up all rights right after. The
//! goodbye takes root to the end, some seconds.
//! Linux changes a running connection this way since 6.11.

use std::collections::HashMap;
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
/// How long to wait for an answer of a device that rests.
const ANSWER: Duration = Duration::from_secs(5);
/// How long after the change of the timeout to say goodbye: with this, a
/// remote control was seen to call again.
const SETTLE: Duration = Duration::from_secs(3);

// Linux: include/net/bluetooth/{bluetooth,hci,mgmt}.h
const BTPROTO_HCI: libc::c_int = 1;
const HCI_DEV_NONE: u16 = 0xffff;
const HCI_CHANNEL_RAW: u16 = 0;
const HCI_CHANNEL_CONTROL: u16 = 3;
const SOL_HCI: libc::c_int = 0;
const HCI_FILTER: libc::c_int = 2;
/// `_IOR('H', 212, int)`: the connections of an adapter.
const HCIGETCONNLIST: u32 = 0x8004_48d4;
const LE_LINK: u8 = 0x80;
const BT_CONNECTED: u16 = 1;
const MGMT_OP_READ_INDEX_LIST: u16 = 0x0003;
const MGMT_OP_GET_CONNECTIONS: u16 = 0x0015;
const MGMT_OP_REMOVE_DEVICE: u16 = 0x0034;
const MGMT_OP_LOAD_CONN_PARAM: u16 = 0x0035;
const MGMT_EV_CMD_COMPLETE: u16 = 0x0001;
const MGMT_EV_CMD_STATUS: u16 = 0x0002;
const MGMT_EV_DEVICE_CONNECTED: u16 = 0x000b;
const MGMT_EV_NEW_CONN_PARAM: u16 = 0x001c;
// The Bluetooth specification: commands to an adapter and its answers.
const HCI_COMMAND: u8 = 1;
const HCI_EVENT: u8 = 4;
const HCI_OP_DISCONNECT: u16 = 0x0406;
const HCI_OP_LE_CONN_UPDATE: u16 = 0x2013;
const HCI_EV_DISCONN_COMPLETE: u8 = 0x05;
const HCI_EV_LE_META: u8 = 0x3e;
const HCI_EV_LE_CONN_UPDATE_COMPLETE: u8 = 0x03;
/// The reason of the goodbye: "terminated due to power off".
const POWER_OFF: u8 = 0x15;

type Address = [u8; 6];
/// A device: the adapter's number, its address and the address' type.
type Device = (u16, [u8; 7]);

/// A connection of an adapter.
#[derive(Debug, PartialEq, Eq)]
struct Connection {
    handle: u16,
    address: Address,
}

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

/// A device's address without its type.
fn address(d: &Device) -> Address {
    std::array::from_fn(|i| d.1[i])
}

/// The end of a device's address, enough to tell devices apart.
fn name(address: &[u8]) -> String {
    format!("device ..:{:02X}:{:02X}", address[1], address[0])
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

/// Where BlueZ keeps what it knows of devices.
const BLUEZ_FILES: &str = "/var/lib/bluetooth";

/// The times devices asked for last, by address, from BlueZ's files
/// (`<adapter>/<device>/info`). A device that connected before this program
/// started has asked already, and the kernel does not tell it again.
fn all_stored(dir: &Path) -> HashMap<Address, Times> {
    let sub = |d: &Path| std::fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path()).collect::<Vec<_>>();
    let mut all = HashMap::new();
    for device in sub(dir).iter().flat_map(|adapter| sub(adapter)) {
        let name = device.file_name().and_then(|n| n.to_str()).unwrap_or_default();
        let bytes: Vec<u8> = name.split(':').rev().filter_map(|b| u8::from_str_radix(b, 16).ok()).collect();
        let Ok(address) = Address::try_from(bytes) else { continue };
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
    stored: HashMap<Address, Times>,
    due: HashMap<Device, (Instant, Times)>,
    /// How often the timeout was raised in the present connection.
    raised: HashMap<Device, u32>,
}

impl Plan {
    fn take(&mut self, e: Event, now: Instant) {
        match e {
            Event::Adapters(_) => {}
            Event::Connections(list) => {
                for d in list {
                    if let Some(t) = self.stored.get(&address(&d)).copied()
                        && !self.due.contains_key(&d)
                    {
                        self.take(Event::Times(d, t), now);
                    }
                }
            }
            Event::Connected(d) => {
                self.due.remove(&d);
                self.raised.remove(&d);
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

/// The kernel's management interface for Bluetooth, or an adapter itself.
fn open(adapter: u16, channel: u16) -> anyhow::Result<OwnedFd> {
    // SAFETY: plain system calls; the address is a valid sockaddr_hci
    // (three 16-bit numbers) of the size given.
    unsafe {
        let fd = libc::socket(libc::AF_BLUETOOTH, libc::SOCK_RAW | libc::SOCK_CLOEXEC, BTPROTO_HCI);
        if fd < 0 {
            return Err(io::Error::last_os_error()).context("this kernel has no Bluetooth");
        }
        let fd = OwnedFd::from_raw_fd(fd);
        let address: [u16; 3] = [libc::AF_BLUETOOTH as u16, adapter, channel];
        let len = std::mem::size_of_val(&address) as libc::socklen_t;
        if libc::bind(fd.as_raw_fd(), address.as_ptr().cast(), len) != 0 {
            return Err(io::Error::last_os_error()).context("cannot open the Bluetooth of the kernel");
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

/// Wait for the next message, until `until` at most.
fn receive(fd: &OwnedFd, until: Option<Instant>) -> io::Result<Option<Vec<u8>>> {
    let ms = until.map_or(-1, |t| {
        let left = t.saturating_duration_since(Instant::now());
        left.as_millis().min(60_000) as libc::c_int + 1
    });
    let mut buf = vec![0u8; 2048];
    // SAFETY: one valid pollfd, and a buffer of the length given.
    let n = unsafe {
        let mut p = libc::pollfd { fd: fd.as_raw_fd(), events: libc::POLLIN, revents: 0 };
        match libc::poll(&mut p, 1, ms) {
            0 => return Ok(None),
            n if n < 0 => n as isize,
            _ => libc::read(fd.as_raw_fd(), buf.as_mut_ptr().cast(), buf.len()),
        }
    };
    if n < 0 {
        let e = io::Error::last_os_error();
        return if e.kind() == io::ErrorKind::Interrupted { Ok(None) } else { Err(e) };
    }
    buf.truncate(n as usize);
    Ok(Some(buf))
}

fn send(fd: &OwnedFd, msg: &[u8]) -> io::Result<()> {
    // SAFETY: the buffer is valid for the length given.
    let n = unsafe { libc::write(fd.as_raw_fd(), msg.as_ptr().cast(), msg.len()) };
    if n < 0 { Err(io::Error::last_os_error()) } else { Ok(()) }
}

/// A command to an adapter.
fn hci_command(op: u16, body: &[u8]) -> Vec<u8> {
    let mut b = vec![HCI_COMMAND];
    b.extend(op.to_le_bytes());
    b.push(body.len() as u8);
    b.extend(body);
    b
}

/// What an adapter answers about a connection, by its handle.
#[derive(Debug, PartialEq, Eq)]
enum Answer {
    Changed(u16),
    Ended(u16),
}

fn answer(msg: &[u8]) -> Option<Answer> {
    if *msg.first()? != HCI_EVENT {
        return None;
    }
    // After the event's code and length: its status and the handle.
    match *msg.get(1)? {
        HCI_EV_DISCONN_COMPLETE => Some(Answer::Ended(u16_at(msg, 4)?)),
        HCI_EV_LE_META if *msg.get(3)? == HCI_EV_LE_CONN_UPDATE_COMPLETE => Some(Answer::Changed(u16_at(msg, 5)?)),
        _ => None,
    }
}

/// Send a command to an adapter and wait for the answer; whether it came.
fn ask(fd: &OwnedFd, msg: &[u8], wanted: Answer) -> io::Result<bool> {
    send(fd, msg)?;
    let until = Instant::now() + ANSWER;
    while Instant::now() < until {
        if receive(fd, Some(until))?.as_deref().and_then(answer).is_some_and(|a| a == wanted) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The kernel's answer to `HCIGETCONNLIST`: the handles and addresses of the
/// devices connected with Bluetooth LE. The others do not rest.
fn connections(list: &[u8]) -> Vec<Connection> {
    let n = u16_at(list, 2).unwrap_or(0);
    // Handle (2 bytes), address (6), type (1), direction (1), state (2), mode (4).
    list.get(4..)
        .unwrap_or_default()
        .as_chunks::<16>()
        .0
        .iter()
        .take(n.into())
        .filter(|c| c[8] == LE_LINK && u16_at(&c[..], 10) == Some(BT_CONNECTED))
        .filter_map(|c| Some(Connection { handle: u16_at(&c[..], 0)?, address: c[2..8].try_into().ok()? }))
        .collect()
}

/// An adapter itself, and the devices connected to it.
fn open_adapter(adapter: u16) -> anyhow::Result<(OwnedFd, Vec<Connection>)> {
    const MOST: u16 = 16;
    let fd = open(adapter, HCI_CHANNEL_RAW)?;
    // Which messages to pass on: events, of these two kinds.
    let filter: [u32; 4] = [1 << HCI_EVENT, 1 << HCI_EV_DISCONN_COMPLETE, 1 << (HCI_EV_LE_META - 32), 0];
    let mut list = [0u8; 4 + 16 * MOST as usize];
    list[..2].copy_from_slice(&adapter.to_le_bytes());
    list[2..4].copy_from_slice(&MOST.to_le_bytes());
    // SAFETY: both point to memory of the size the kernel expects (struct
    // hci_filter; struct hci_conn_list_req with room for MOST connections).
    unsafe {
        let len = std::mem::size_of_val(&filter) as libc::socklen_t;
        if libc::setsockopt(fd.as_raw_fd(), SOL_HCI, HCI_FILTER, filter.as_ptr().cast(), len) != 0
            || libc::ioctl(fd.as_raw_fd(), HCIGETCONNLIST as _, list.as_mut_ptr()) != 0
        {
            return Err(io::Error::last_os_error()).context("cannot read the connections");
        }
    }
    Ok((fd, connections(&list)))
}

/// End the connections of an adapter in a way the devices notice.
fn say_goodbye(control: &OwnedFd, adapter: u16, stored: &HashMap<Address, Times>) -> anyhow::Result<()> {
    let (fd, all) = open_adapter(adapter)?;
    // The time a device asked for, where the service has raised it.
    let mut changed = false;
    for Connection { handle, address } in &all {
        if let Some(t) = stored.get(address).filter(|t| t.longer().is_some()) {
            let body: Vec<u8> =
                [*handle, t.min, t.max, t.latency, t.timeout, 1, 1].iter().flat_map(|v| v.to_le_bytes()).collect();
            changed |= ask(&fd, &hci_command(HCI_OP_LE_CONN_UPDATE, &body), Answer::Changed(*handle))?;
        }
    }
    if changed {
        std::thread::sleep(SETTLE);
    }
    for Connection { handle, address } in &all {
        // The kernel is not to connect the device again by itself: it calls
        // at once. BlueZ tells the kernel about it anew when it starts. An
        // address is public or random; the kernel finds it with one of them.
        for kind in [1, 2] {
            let mut device = address.to_vec();
            device.push(kind);
            send(control, &command(MGMT_OP_REMOVE_DEVICE, adapter, &device))?;
        }
        let [low, high] = handle.to_le_bytes();
        let heard = ask(&fd, &hci_command(HCI_OP_DISCONNECT, &[low, high, POWER_OFF]), Answer::Ended(*handle))?;
        println!("{} {} the goodbye", name(address), if heard { "has heard" } else { "has not answered to" });
    }
    Ok(())
}

fn goodbye() -> anyhow::Result<()> {
    let control = open(HCI_DEV_NONE, HCI_CHANNEL_CONTROL)?;
    let stored = all_stored(Path::new(BLUEZ_FILES));
    for entry in std::fs::read_dir("/sys/class/bluetooth").into_iter().flatten().flatten() {
        // Adapters are called hci0, their connections hci0:64.
        let adapter = entry.file_name().to_str().and_then(|n| n.strip_prefix("hci")?.parse().ok());
        if let Some(adapter) = adapter {
            say_goodbye(&control, adapter, &stored)?;
        }
    }
    Ok(())
}

fn main() -> anyhow::Result<()> {
    match std::env::args().nth(1).as_deref() {
        None => {}
        Some("goodbye") => return goodbye(),
        Some(_) => {
            println!("prmp-bluetooth {}", env!("CARGO_PKG_VERSION"));
            println!("Keeps a Bluetooth remote control's connection through short breaks. Start it as root.");
            println!("With `goodbye`, it ends the connections properly, before Bluetooth stops.");
            return Ok(());
        }
    }
    let fd = open(HCI_DEV_NONE, HCI_CHANNEL_CONTROL)?;
    let mut plan = Plan { stored: all_stored(Path::new(BLUEZ_FILES)), ..Plan::default() };
    give_up_rights()?;
    println!("prmp-bluetooth {} waits for connections", env!("CARGO_PKG_VERSION"));
    send(&fd, &command(MGMT_OP_READ_INDEX_LIST, HCI_DEV_NONE, &[]))?;
    loop {
        let msg = receive(&fd, plan.next()).context("the kernel's Bluetooth management ended")?;
        let e = msg.as_deref().and_then(event);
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
                name(&d.1),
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
        assert_eq!(
            event(&message(MGMT_EV_CMD_COMPLETE, &[3, 0, 0, 2, 0, 0, 0, 1, 0])),
            Some(Event::Adapters(vec![0, 1]))
        );
        assert_eq!(event(&message(MGMT_EV_CMD_COMPLETE, &[3, 0, 0, 3, 0, 0, 0, 1, 0])), None, "fewer than it says");
        let mut list = vec![0x15, 0, 0, 1, 0];
        list.extend(D.1);
        assert_eq!(event(&message(MGMT_EV_CMD_COMPLETE, &list)), Some(Event::Connections(vec![D])));
        assert_eq!(event(&message(MGMT_EV_CMD_COMPLETE, &[0x15, 0, 0x0f])), None, "the adapter is off");
        assert_eq!(command(MGMT_OP_REMOVE_DEVICE, 1, &D.1), [0x34, 0, 1, 0, 7, 0, 0x40, 0xa1, 3, 2, 1, 0xc0, 1]);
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
    fn talking_to_an_adapter() {
        assert_eq!(hci_command(HCI_OP_DISCONNECT, &[0x40, 0, POWER_OFF]), [1, 6, 4, 3, 0x40, 0, 0x15]);
        let ended = [4, 5, 4, 0, 0x40, 0, 0x16];
        let changed = [4, 0x3e, 10, 3, 0, 0x40, 0, 8, 0, 99, 0, 0x90, 1];
        assert_eq!(answer(&ended), Some(Answer::Ended(0x40)));
        assert_eq!(answer(&changed), Some(Answer::Changed(0x40)));
        assert_eq!(answer(&[4, 0x3e, 12, 2, 1, 0, 0, 0]), None, "a device that calls");
        for n in 0..6 {
            assert_eq!(answer(&ended[..n]), None, "cut short");
            assert_eq!(answer(&changed[..n]), None, "cut short");
        }

        let device = |handle: u8, kind: u8, state: u8| {
            let mut c = vec![handle, 0];
            c.extend(&D.1[..6]);
            c.extend([kind, 1, state, 0, 0, 0, 0, 0]);
            c
        };
        let mut list = vec![0, 0, 3, 0];
        for c in [device(0x40, LE_LINK, 1), device(0x41, 1, 1), device(0x42, LE_LINK, 5), device(0x43, LE_LINK, 1)] {
            list.extend(c);
        }
        // Three count: one that rests, a classic one, and one that connects.
        assert_eq!(connections(&list), [Connection { handle: 0x40, address: address(&D) }]);
        assert!(connections(&[]).is_empty());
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
