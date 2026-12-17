//! CEC messages and the bus state machine (pure logic, unit-tested).

use serde::Serialize;

pub mod op {
    pub const FEATURE_ABORT: u8 = 0x00;
    pub const IMAGE_VIEW_ON: u8 = 0x04;
    pub const TEXT_VIEW_ON: u8 = 0x0d;
    pub const STANDBY: u8 = 0x36;
    pub const USER_CONTROL_PRESSED: u8 = 0x44;
    pub const USER_CONTROL_RELEASED: u8 = 0x45;
    pub const GIVE_OSD_NAME: u8 = 0x46;
    pub const SET_OSD_NAME: u8 = 0x47;
    pub const SYSTEM_AUDIO_MODE_REQUEST: u8 = 0x70;
    pub const GIVE_AUDIO_STATUS: u8 = 0x71;
    pub const SET_SYSTEM_AUDIO_MODE: u8 = 0x72;
    pub const REPORT_AUDIO_STATUS: u8 = 0x7a;
    pub const ROUTING_CHANGE: u8 = 0x80;
    pub const ROUTING_INFORMATION: u8 = 0x81;
    pub const ACTIVE_SOURCE: u8 = 0x82;
    pub const GIVE_PHYSICAL_ADDR: u8 = 0x83;
    pub const REPORT_PHYSICAL_ADDR: u8 = 0x84;
    pub const REQUEST_ACTIVE_SOURCE: u8 = 0x85;
    pub const SET_STREAM_PATH: u8 = 0x86;
    pub const DEVICE_VENDOR_ID: u8 = 0x87;
    pub const VENDOR_COMMAND: u8 = 0x89;
    pub const GIVE_DEVICE_VENDOR_ID: u8 = 0x8c;
    pub const MENU_REQUEST: u8 = 0x8d;
    pub const MENU_STATUS: u8 = 0x8e;
    pub const GIVE_DEVICE_POWER_STATUS: u8 = 0x8f;
    pub const REPORT_POWER_STATUS: u8 = 0x90;
    pub const GET_MENU_LANGUAGE: u8 = 0x91;
    pub const INACTIVE_SOURCE: u8 = 0x9d;
    pub const CEC_VERSION: u8 = 0x9e;
    pub const GET_CEC_VERSION: u8 = 0x9f;
    pub const VENDOR_COMMAND_WITH_ID: u8 = 0xa0;
    pub const ABORT: u8 = 0xff;
}

/// Feature-abort reasons.
pub const ABORT_UNRECOGNIZED_OP: u8 = 0;
pub const ABORT_REFUSED: u8 = 4;

/// User control codes (remote-control keys).
pub mod key {
    pub const SELECT: u8 = 0x00;
    pub const UP: u8 = 0x01;
    pub const DOWN: u8 = 0x02;
    pub const LEFT: u8 = 0x03;
    pub const RIGHT: u8 = 0x04;
    pub const ROOT_MENU: u8 = 0x09;
    pub const CONTENTS_MENU: u8 = 0x0b;
    /// Exit; many remotes' Back key.
    pub const EXIT: u8 = 0x0d;
    pub const NUMBER_0: u8 = 0x20;
    pub const NUMBER_9: u8 = 0x29;
    pub const CHANNEL_UP: u8 = 0x30;
    pub const CHANNEL_DOWN: u8 = 0x31;
    pub const DISPLAY_INFORMATION: u8 = 0x35;
    pub const POWER: u8 = 0x40;
    pub const VOLUME_UP: u8 = 0x41;
    pub const VOLUME_DOWN: u8 = 0x42;
    pub const MUTE: u8 = 0x43;
    pub const PLAY: u8 = 0x44;
    pub const STOP: u8 = 0x45;
    pub const PAUSE: u8 = 0x46;
    pub const REWIND: u8 = 0x48;
    pub const FAST_FORWARD: u8 = 0x49;
    pub const FORWARD: u8 = 0x4b;
    pub const BACKWARD: u8 = 0x4c;
    pub const ELECTRONIC_PROGRAM_GUIDE: u8 = 0x53;
    pub const PLAY_FUNCTION: u8 = 0x60;
    pub const PAUSE_PLAY_FUNCTION: u8 = 0x61;
    pub const STOP_FUNCTION: u8 = 0x64;
    pub const POWER_OFF_FUNCTION: u8 = 0x6c;
    pub const POWER_ON_FUNCTION: u8 = 0x6d;
    /// Samsung's (Anynet+) Return key, as libcec names it.
    pub const AN_RETURN: u8 = 0x91;
    /// Samsung's (Anynet+) channel list key.
    pub const AN_CHANNELS_LIST: u8 = 0x96;
}

pub const LA_TV: u8 = 0;
pub const LA_AUDIO_SYSTEM: u8 = 5;
pub const LA_BROADCAST: u8 = 15;

/// A CEC frame: header byte (initiator << 4 | destination), opcode, operands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    pub initiator: u8,
    pub destination: u8,
    pub opcode: Option<u8>,
    pub operands: Vec<u8>,
}

impl Message {
    pub fn new(initiator: u8, destination: u8, opcode: u8, operands: &[u8]) -> Self {
        Message { initiator, destination, opcode: Some(opcode), operands: operands.to_vec() }
    }

    pub fn from_bytes(b: &[u8]) -> Option<Self> {
        let h = *b.first()?;
        Some(Message {
            initiator: h >> 4,
            destination: h & 0xf,
            opcode: b.get(1).copied(),
            operands: b.get(2..).map(<[u8]>::to_vec).unwrap_or_default(),
        })
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut v = vec![(self.initiator << 4) | (self.destination & 0xf)];
        if let Some(o) = self.opcode {
            v.push(o);
            v.extend_from_slice(&self.operands);
        }
        v
    }

    pub fn is_broadcast(&self) -> bool {
        self.destination == LA_BROADCAST
    }

    /// First two operands as a physical address.
    pub fn phys_addr(&self) -> Option<u16> {
        Some(u16::from_be_bytes([*self.operands.first()?, *self.operands.get(1)?]))
    }
}

pub fn pa_bytes(pa: u16) -> [u8; 2] {
    pa.to_be_bytes()
}

pub fn pa_string(pa: u16) -> String {
    format!("{}.{}.{}.{}", pa >> 12, (pa >> 8) & 0xf, (pa >> 4) & 0xf, pa & 0xf)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PowerStatus {
    On,
    Standby,
    ToOn,
    ToStandby,
    Unknown,
}

impl PowerStatus {
    pub fn from_byte(b: u8) -> Self {
        match b {
            0 => PowerStatus::On,
            1 => PowerStatus::Standby,
            2 => PowerStatus::ToOn,
            3 => PowerStatus::ToStandby,
            _ => PowerStatus::Unknown,
        }
    }
    pub fn is_on(self) -> bool {
        matches!(self, PowerStatus::On | PowerStatus::ToOn)
    }
}

/// Things the player should react to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BusEvent {
    /// The TV reported or announced a power state.
    TvPower(PowerStatus),
    /// A device became the active source (`ours` = it is us).
    ActiveSource { phys_addr: u16, ours: bool },
    /// A `<Standby>` was received from `from` (to us or broadcast).
    Standby { from: u8 },
    /// The TV selected our input (`<Set Stream Path>` to our address).
    StreamPathToUs,
    /// Our physical address changed (hotplug); `None` = invalid.
    AddressChanged(Option<u16>),
    /// A remote-control key was pressed (RC passthrough from the TV).
    Key(u8),
}

/// What we know about the bus, kept up to date from received messages.
#[derive(Debug, Clone, Default)]
pub struct BusState {
    pub phys_addr: Option<u16>,
    pub log_addr: Option<u8>,
    pub active_source: Option<u16>,
    /// The last active source seen, kept when the TV goes to standby (it
    /// usually comes back on that input) and when nobody answers.
    pub last_route: Option<u16>,
    pub tv_power: Option<PowerStatus>,
    pub audio_system_present: Option<bool>,
    /// We show a menu (prmpd's guide on the TV): told the TV with
    /// `<Menu Status>`, so that it passes the remote's keys on.
    pub menu_active: bool,
}

/// Whether the physical address `route` is `to` or a device in front of
/// it (its leading digits up to the first 0 are the same as `to`'s).
fn leads_to(route: u16, to: u16) -> bool {
    let depth = (0..4).take_while(|i| (route >> (12 - 4 * i)) & 0xf != 0).count();
    if depth == 0 {
        return false; // the TV itself (0.0.0.0)
    }
    let mask = !(0xffffu16 >> (4 * depth));
    route == to & mask && route & !mask == 0
}

impl BusState {
    pub fn we_are_active(&self) -> bool {
        self.phys_addr.is_some() && self.active_source == self.phys_addr
    }

    /// Another device the TV shows, or showed last as far as known (the
    /// active source, else the last route seen). `None`: the player, or
    /// nothing known (say, the TV was switched by its own remote).
    /// A route to a device in front of the player (a soundbar or receiver
    /// it is plugged into, `1.0.0.0` for `1.1.0.0`) counts as the player.
    pub fn other_source(&self) -> Option<u16> {
        let ours = self.phys_addr;
        self.active_source.or(self.last_route).filter(|pa| !ours.is_some_and(|o| leads_to(*pa, o)))
    }

    /// Whether the path `pa` ends at the player or at a device it is
    /// plugged into.
    fn leads_to_us(&self, pa: u16) -> bool {
        self.phys_addr.is_some_and(|o| leads_to(pa, o))
    }

    /// Process a received message: returns replies to send and events.
    pub fn handle(&mut self, m: &Message) -> (Vec<Message>, Vec<BusEvent>) {
        let mut replies = Vec::new();
        let mut events = Vec::new();
        let Some(opcode) = m.opcode else { return (replies, events) };
        let me = self.log_addr.unwrap_or(LA_BROADCAST);
        let reply = |op: u8, operands: &[u8]| Message::new(me, m.initiator, op, operands);
        // A TV that switches inputs (or asks for the active source) is on,
        // whatever it said before (it may have been switched on by its own
        // remote without telling).
        if m.initiator == LA_TV
            && matches!(opcode, op::ROUTING_CHANGE | op::SET_STREAM_PATH | op::REQUEST_ACTIVE_SOURCE)
            && self.tv_power != Some(PowerStatus::On)
        {
            self.tv_power = Some(PowerStatus::On);
            events.push(BusEvent::TvPower(PowerStatus::On));
        }
        match opcode {
            op::ACTIVE_SOURCE => {
                if let Some(pa) = m.phys_addr() {
                    self.active_source = Some(pa);
                    let ours = Some(pa) == self.phys_addr;
                    events.push(BusEvent::ActiveSource { phys_addr: pa, ours });
                    if m.initiator == LA_TV {
                        self.tv_power = Some(PowerStatus::On);
                    }
                }
            }
            // The TV switched inputs: the new route is the active path. A
            // route to a device the player is plugged into (`1.0.0.0` for
            // `1.1.0.0`) leads to the player (0.7.19; before, it counted as
            // another source, and playback paused when the TV switched to the
            // receiver the player is on).
            op::ROUTING_CHANGE => {
                if m.operands.len() >= 4 {
                    let pa = u16::from_be_bytes([m.operands[2], m.operands[3]]);
                    self.active_source = Some(pa);
                    events.push(BusEvent::ActiveSource { phys_addr: pa, ours: self.leads_to_us(pa) });
                }
            }
            // A receiver or soundbar with inputs says which one it shows:
            // the player's, then the player is shown (0.7.19). Others are
            // left alone, as before: a soundbar may announce its input
            // when it wakes with the TV, without the TV showing it.
            op::ROUTING_INFORMATION => {
                if let Some(pa) = m.phys_addr().filter(|&pa| self.leads_to_us(pa)) {
                    self.active_source = Some(pa);
                    events.push(BusEvent::ActiveSource { phys_addr: pa, ours: true });
                }
            }
            op::SET_STREAM_PATH => {
                if let Some(pa) = m.phys_addr() {
                    if Some(pa) == self.phys_addr {
                        self.active_source = Some(pa);
                        replies.push(Message::new(me, LA_BROADCAST, op::ACTIVE_SOURCE, &pa_bytes(pa)));
                        events.push(BusEvent::StreamPathToUs);
                    } else {
                        self.active_source = Some(pa);
                        events.push(BusEvent::ActiveSource { phys_addr: pa, ours: self.leads_to_us(pa) });
                    }
                }
            }
            op::INACTIVE_SOURCE => {
                // That device has nothing to show any more.
                if let Some(pa) = m.phys_addr() {
                    if self.active_source == Some(pa) {
                        self.active_source = None;
                    }
                    if self.last_route == Some(pa) {
                        self.last_route = None;
                    }
                }
            }
            op::REQUEST_ACTIVE_SOURCE => {
                if self.we_are_active() {
                    replies.push(Message::new(me, LA_BROADCAST, op::ACTIVE_SOURCE, &pa_bytes(self.phys_addr.unwrap())));
                }
            }
            op::STANDBY => {
                if m.initiator == LA_TV {
                    self.tv_power = Some(PowerStatus::Standby);
                    self.active_source = None;
                    events.push(BusEvent::TvPower(PowerStatus::Standby));
                }
                events.push(BusEvent::Standby { from: m.initiator });
            }
            op::REPORT_POWER_STATUS => {
                if let Some(&b) = m.operands.first() {
                    let st = PowerStatus::from_byte(b);
                    if m.initiator == LA_TV {
                        self.tv_power = Some(st);
                        events.push(BusEvent::TvPower(st));
                    }
                }
            }
            op::GIVE_DEVICE_POWER_STATUS if !m.is_broadcast() => {
                replies.push(reply(op::REPORT_POWER_STATUS, &[0]));
            }
            op::MENU_REQUEST if !m.is_broadcast() => {
                // 0: activated (a menu on screen), 1: deactivated.
                replies.push(reply(op::MENU_STATUS, &[u8::from(!self.menu_active)]));
            }
            op::USER_CONTROL_PRESSED => {
                if let Some(&k) = m.operands.first() {
                    events.push(BusEvent::Key(k));
                }
            }
            // Messages we see but need not answer.
            op::USER_CONTROL_RELEASED
            | op::FEATURE_ABORT
            | op::REPORT_PHYSICAL_ADDR
            | op::DEVICE_VENDOR_ID
            | op::SET_OSD_NAME
            | op::REPORT_AUDIO_STATUS
            | op::SET_SYSTEM_AUDIO_MODE
            | op::CEC_VERSION
            | op::IMAGE_VIEW_ON
            | op::TEXT_VIEW_ON => {}
            _ => {
                // Directed messages we do not support: tell the sender (never
                // for broadcasts, never in reply to a Feature Abort).
                if !m.is_broadcast() && opcode != op::FEATURE_ABORT && opcode != op::ABORT {
                    replies.push(reply(op::FEATURE_ABORT, &[opcode, ABORT_UNRECOGNIZED_OP]));
                } else if opcode == op::ABORT && !m.is_broadcast() {
                    replies.push(reply(op::FEATURE_ABORT, &[opcode, ABORT_REFUSED]));
                }
            }
        }
        if let Some(pa) = self.active_source {
            self.last_route = Some(pa);
        }
        (replies, events)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state() -> BusState {
        BusState { phys_addr: Some(0x4000), log_addr: Some(4), ..Default::default() }
    }

    #[test]
    fn bytes_roundtrip() {
        let m = Message::new(4, 0, op::IMAGE_VIEW_ON, &[]);
        assert_eq!(m.to_bytes(), vec![0x40, 0x04]);
        // Waking a TV without an address of our own: from Unregistered.
        assert_eq!(Message::new(LA_BROADCAST, LA_TV, op::IMAGE_VIEW_ON, &[]).to_bytes(), vec![0xf0, 0x04]);
        assert_eq!(Message::from_bytes(&[0x0f, 0x82, 0x40, 0x00]).unwrap().phys_addr(), Some(0x4000));
        assert_eq!(pa_string(0x3100), "3.1.0.0");
    }

    #[test]
    fn active_source_tracking() {
        let mut s = state();
        let (r, e) = s.handle(&Message::new(0, 15, op::ACTIVE_SOURCE, &[0x40, 0x00]));
        assert!(r.is_empty());
        assert_eq!(e, vec![BusEvent::ActiveSource { phys_addr: 0x4000, ours: true }]);
        assert!(s.we_are_active());
        let (r, _) = s.handle(&Message::new(0, 15, op::REQUEST_ACTIVE_SOURCE, &[]));
        assert_eq!(r, vec![Message::new(4, 15, op::ACTIVE_SOURCE, &[0x40, 0x00])]);
        s.handle(&Message::new(0, 15, op::ROUTING_CHANGE, &[0x40, 0x00, 0x10, 0x00]));
        assert!(!s.we_are_active());
        let (r, _) = s.handle(&Message::new(0, 15, op::REQUEST_ACTIVE_SOURCE, &[]));
        assert!(r.is_empty());
    }

    #[test]
    fn stream_path_and_standby() {
        let mut s = state();
        let (r, e) = s.handle(&Message::new(0, 15, op::SET_STREAM_PATH, &[0x40, 0x00]));
        assert_eq!(r, vec![Message::new(4, 15, op::ACTIVE_SOURCE, &[0x40, 0x00])]);
        assert_eq!(e, vec![BusEvent::TvPower(PowerStatus::On), BusEvent::StreamPathToUs]);
        let (_, e) = s.handle(&Message::new(0, 15, op::STANDBY, &[]));
        assert_eq!(e, vec![BusEvent::TvPower(PowerStatus::Standby), BusEvent::Standby { from: 0 }]);
        assert_eq!(s.tv_power, Some(PowerStatus::Standby));
        assert!(!s.we_are_active());
        // Switched on with its own remote, the TV selects the player's input:
        // it is on again.
        let (_, e) = s.handle(&Message::new(0, 15, op::SET_STREAM_PATH, &[0x40, 0x00]));
        assert_eq!(e, vec![BusEvent::TvPower(PowerStatus::On), BusEvent::StreamPathToUs]);
        assert_eq!(s.tv_power, Some(PowerStatus::On));
        let (_, e) = s.handle(&Message::new(0, 15, op::ROUTING_CHANGE, &[0x40, 0x00, 0x10, 0x00]));
        assert_eq!(e, vec![BusEvent::ActiveSource { phys_addr: 0x1000, ours: false }], "already known to be on");
    }

    #[test]
    fn player_behind_a_receiver() {
        let mut s = BusState { phys_addr: Some(0x1100), log_addr: Some(4), ..Default::default() };
        // The TV switches to the receiver's input: towards the player.
        let (_, e) = s.handle(&Message::new(0, 15, op::ROUTING_CHANGE, &[0x20, 0x00, 0x10, 0x00]));
        assert_eq!(
            e,
            vec![BusEvent::TvPower(PowerStatus::On), BusEvent::ActiveSource { phys_addr: 0x1000, ours: true }]
        );
        // The receiver says which of its inputs: the player's.
        let (_, e) = s.handle(&Message::new(5, 15, op::ROUTING_INFORMATION, &[0x11, 0x00]));
        assert_eq!(e, vec![BusEvent::ActiveSource { phys_addr: 0x1100, ours: true }]);
        assert!(s.we_are_active());
        // Another of its inputs: left alone (a soundbar may say so when it
        // wakes with the TV); another input of the TV: someone else.
        let (_, e) = s.handle(&Message::new(5, 15, op::ROUTING_INFORMATION, &[0x12, 0x00]));
        assert!(e.is_empty());
        assert!(s.we_are_active());
        let (_, e) = s.handle(&Message::new(0, 15, op::SET_STREAM_PATH, &[0x20, 0x00]));
        assert_eq!(e, vec![BusEvent::ActiveSource { phys_addr: 0x2000, ours: false }]);
        let (_, e) = s.handle(&Message::new(0, 15, op::SET_STREAM_PATH, &[0x10, 0x00]));
        assert_eq!(e, vec![BusEvent::ActiveSource { phys_addr: 0x1000, ours: true }]);
        // The TV's own tuner (0.0.0.0) is never the player.
        let (_, e) = s.handle(&Message::new(0, 15, op::ROUTING_CHANGE, &[0x10, 0x00, 0x00, 0x00]));
        assert_eq!(e, vec![BusEvent::ActiveSource { phys_addr: 0x0000, ours: false }]);
    }

    #[test]
    fn routes_in_front_of_the_player() {
        assert!(leads_to(0x1100, 0x1100));
        assert!(leads_to(0x1000, 0x1100), "a receiver the player is plugged into");
        assert!(!leads_to(0x2000, 0x1100));
        assert!(!leads_to(0x1200, 0x1100));
        assert!(!leads_to(0x1110, 0x1100), "a device behind the player is not the player");
        assert!(!leads_to(0x0000, 0x1100), "the TV's own tuner");
    }

    #[test]
    fn other_source_survives_standby() {
        let mut s = state();
        assert_eq!(s.other_source(), None, "nothing known");
        s.handle(&Message::new(0, 15, op::ACTIVE_SOURCE, &[0x40, 0x00]));
        s.handle(&Message::new(0, 15, op::STANDBY, &[]));
        // The TV comes back on the player's input (its own remote): no one
        // else is known.
        assert_eq!((s.active_source, s.other_source()), (None, None));
        s.handle(&Message::new(8, 15, op::ACTIVE_SOURCE, &[0x10, 0x00]));
        s.handle(&Message::new(0, 15, op::STANDBY, &[]));
        assert_eq!(s.other_source(), Some(0x1000), "the TV last showed the other device");
        s.handle(&Message::new(8, 0, op::INACTIVE_SOURCE, &[0x10, 0x00]));
        assert_eq!(s.other_source(), None, "that device has stopped");
    }

    #[test]
    fn replies_and_aborts() {
        let mut s = state();
        let (r, _) = s.handle(&Message::new(0, 4, op::GIVE_DEVICE_POWER_STATUS, &[]));
        assert_eq!(r, vec![Message::new(4, 0, op::REPORT_POWER_STATUS, &[0])]);
        let (r, _) = s.handle(&Message::new(0, 4, 0x33, &[]));
        assert_eq!(r, vec![Message::new(4, 0, op::FEATURE_ABORT, &[0x33, ABORT_UNRECOGNIZED_OP])]);
        let (r, _) = s.handle(&Message::new(0, 15, 0x33, &[]));
        assert!(r.is_empty(), "never abort broadcasts");
        let (r, _) = s.handle(&Message::new(0, 4, op::FEATURE_ABORT, &[0x71, 0]));
        assert!(r.is_empty(), "never abort an abort");
        let (_, e) = s.handle(&Message::new(0, 4, op::USER_CONTROL_PRESSED, &[key::PAUSE]));
        assert_eq!(e, vec![BusEvent::Key(key::PAUSE)]);
        // The menu status follows prmpd's guide on the TV.
        let (r, _) = s.handle(&Message::new(0, 4, op::MENU_REQUEST, &[2]));
        assert_eq!(r, vec![Message::new(4, 0, op::MENU_STATUS, &[1])]);
        s.menu_active = true;
        let (r, _) = s.handle(&Message::new(0, 4, op::MENU_REQUEST, &[2]));
        assert_eq!(r, vec![Message::new(4, 0, op::MENU_STATUS, &[0])]);
    }
}
