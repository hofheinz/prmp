//! CEC messages and the bus state machine (pure logic, unit-tested).

use serde::Serialize;

/// CEC opcodes, named after their messages in the HDMI 1.4b CEC
/// specification (`<Message Name>` in the comments).
pub mod op {
    /// `<Feature Abort>`: a directed message is not supported or refused.
    pub const FEATURE_ABORT: u8 = 0x00;
    /// `<Image View On>`: switches the TV on (out of standby).
    pub const IMAGE_VIEW_ON: u8 = 0x04;
    /// `<Text View On>`: like `<Image View On>`, and also removes the TV's
    /// menus from the screen.
    pub const TEXT_VIEW_ON: u8 = 0x0d;
    /// `<Standby>`.
    pub const STANDBY: u8 = 0x36;
    /// `<User Control Pressed>`: a remote-control key (operand: a [`key`](crate::key) code).
    pub const USER_CONTROL_PRESSED: u8 = 0x44;
    /// `<User Control Released>`.
    pub const USER_CONTROL_RELEASED: u8 = 0x45;
    /// `<Give OSD Name>`.
    pub const GIVE_OSD_NAME: u8 = 0x46;
    /// `<Set OSD Name>`.
    pub const SET_OSD_NAME: u8 = 0x47;
    /// `<System Audio Mode Request>`: with the physical address of the
    /// source, the audio system plays its sound (and comes out of standby).
    pub const SYSTEM_AUDIO_MODE_REQUEST: u8 = 0x70;
    /// `<Give Audio Status>`.
    pub const GIVE_AUDIO_STATUS: u8 = 0x71;
    /// `<Set System Audio Mode>`: the audio system plays the TV's sound from
    /// now on (1), or no longer (0).
    pub const SET_SYSTEM_AUDIO_MODE: u8 = 0x72;
    /// `<Report Audio Status>`: volume 0–100 in bits 0–6, mute in bit 7.
    pub const REPORT_AUDIO_STATUS: u8 = 0x7a;
    /// `<Give System Audio Mode Status>`: does the audio system play the
    /// TV's sound?
    pub const GIVE_SYSTEM_AUDIO_MODE_STATUS: u8 = 0x7d;
    /// `<System Audio Mode Status>`: 1 = on.
    pub const SYSTEM_AUDIO_MODE_STATUS: u8 = 0x7e;
    /// `<Routing Change>`: old and new physical address.
    pub const ROUTING_CHANGE: u8 = 0x80;
    /// `<Routing Information>`: the physical address a switch shows.
    pub const ROUTING_INFORMATION: u8 = 0x81;
    /// `<Active Source>`: physical address of the device that is shown.
    pub const ACTIVE_SOURCE: u8 = 0x82;
    /// `<Give Physical Address>`.
    pub const GIVE_PHYSICAL_ADDR: u8 = 0x83;
    /// `<Report Physical Address>`.
    pub const REPORT_PHYSICAL_ADDR: u8 = 0x84;
    /// `<Request Active Source>`.
    pub const REQUEST_ACTIVE_SOURCE: u8 = 0x85;
    /// `<Set Stream Path>`: the TV asks the device at a physical address to show itself.
    pub const SET_STREAM_PATH: u8 = 0x86;
    /// `<Device Vendor ID>`.
    pub const DEVICE_VENDOR_ID: u8 = 0x87;
    /// `<Vendor Command>`.
    pub const VENDOR_COMMAND: u8 = 0x89;
    /// `<Give Device Vendor ID>`.
    pub const GIVE_DEVICE_VENDOR_ID: u8 = 0x8c;
    /// `<Vendor Remote Button Down>`: a key of the TV maker's own.
    pub const VENDOR_REMOTE_BUTTON_DOWN: u8 = 0x8a;
    /// `<Vendor Remote Button Up>`.
    pub const VENDOR_REMOTE_BUTTON_UP: u8 = 0x8b;
    /// `<Menu Request>`.
    pub const MENU_REQUEST: u8 = 0x8d;
    /// `<Menu Status>`: 0 = a menu is shown, 1 = none.
    pub const MENU_STATUS: u8 = 0x8e;
    /// `<Give Device Power Status>`.
    pub const GIVE_DEVICE_POWER_STATUS: u8 = 0x8f;
    /// `<Report Power Status>`: see [`PowerStatus`](crate::PowerStatus).
    pub const REPORT_POWER_STATUS: u8 = 0x90;
    /// `<Get Menu Language>`.
    pub const GET_MENU_LANGUAGE: u8 = 0x91;
    /// `<Inactive Source>`: the device has nothing to show any more.
    pub const INACTIVE_SOURCE: u8 = 0x9d;
    /// `<CEC Version>`.
    pub const CEC_VERSION: u8 = 0x9e;
    /// `<Get CEC Version>`.
    pub const GET_CEC_VERSION: u8 = 0x9f;
    /// `<Vendor Command With ID>`.
    pub const VENDOR_COMMAND_WITH_ID: u8 = 0xa0;
    /// `<Abort>`: a test message that must be answered with `<Feature Abort>`.
    pub const ABORT: u8 = 0xff;
}

/// `<Feature Abort>` reason: unrecognised opcode.
pub const ABORT_UNRECOGNIZED_OP: u8 = 0;
/// `<Feature Abort>` reason: refused.
pub const ABORT_REFUSED: u8 = 4;

/// User control codes (remote-control keys).
pub mod key {
    /// Select (OK).
    pub const SELECT: u8 = 0x00;
    /// Up.
    pub const UP: u8 = 0x01;
    /// Down.
    pub const DOWN: u8 = 0x02;
    /// Left.
    pub const LEFT: u8 = 0x03;
    /// Right.
    pub const RIGHT: u8 = 0x04;
    /// Root Menu (the Home or Menu key on many remotes).
    pub const ROOT_MENU: u8 = 0x09;
    /// Contents Menu.
    pub const CONTENTS_MENU: u8 = 0x0b;
    /// Exit; many remotes' Back key.
    pub const EXIT: u8 = 0x0d;
    /// Number 0; 1 to 9 follow at 0x21 to 0x29.
    pub const NUMBER_0: u8 = 0x20;
    /// Number 9.
    pub const NUMBER_9: u8 = 0x29;
    /// Channel Up.
    pub const CHANNEL_UP: u8 = 0x30;
    /// Channel Down.
    pub const CHANNEL_DOWN: u8 = 0x31;
    /// Previous Channel.
    pub const PREVIOUS_CHANNEL: u8 = 0x32;
    /// Display Information (Info).
    pub const DISPLAY_INFORMATION: u8 = 0x35;
    /// Power (toggles).
    pub const POWER: u8 = 0x40;
    /// Volume Up.
    pub const VOLUME_UP: u8 = 0x41;
    /// Volume Down.
    pub const VOLUME_DOWN: u8 = 0x42;
    /// Mute (toggles).
    pub const MUTE: u8 = 0x43;
    /// Play.
    pub const PLAY: u8 = 0x44;
    /// Stop.
    pub const STOP: u8 = 0x45;
    /// Pause.
    pub const PAUSE: u8 = 0x46;
    /// Rewind.
    pub const REWIND: u8 = 0x48;
    /// Fast Forward.
    pub const FAST_FORWARD: u8 = 0x49;
    /// Forward: next track or chapter.
    pub const FORWARD: u8 = 0x4b;
    /// Backward: previous track or chapter.
    pub const BACKWARD: u8 = 0x4c;
    /// Electronic Program Guide.
    pub const ELECTRONIC_PROGRAM_GUIDE: u8 = 0x53;
    /// Play Function.
    pub const PLAY_FUNCTION: u8 = 0x60;
    /// Pause-Play Function (toggles).
    pub const PAUSE_PLAY_FUNCTION: u8 = 0x61;
    /// Stop Function.
    pub const STOP_FUNCTION: u8 = 0x64;
    /// Power Off Function.
    pub const POWER_OFF_FUNCTION: u8 = 0x6c;
    /// Power On Function.
    pub const POWER_ON_FUNCTION: u8 = 0x6d;
    /// F1, the blue key.
    pub const F1_BLUE: u8 = 0x71;
    /// F2, the red key.
    pub const F2_RED: u8 = 0x72;
    /// F3, the green key.
    pub const F3_GREEN: u8 = 0x73;
    /// F4, the yellow key.
    pub const F4_YELLOW: u8 = 0x74;
    /// Data: the teletext key on many remotes.
    pub const DATA: u8 = 0x76;
    /// Samsung's (Anynet+) Return key, as libcec names it.
    pub const AN_RETURN: u8 = 0x91;
    /// Samsung's (Anynet+) channel list key.
    pub const AN_CHANNELS_LIST: u8 = 0x96;
}

/// Logical address of the TV.
pub const LA_TV: u8 = 0;
/// Logical address of an audio system (soundbar, AV receiver).
pub const LA_AUDIO_SYSTEM: u8 = 5;
/// Logical address 15: the broadcast destination, and as initiator
/// "Unregistered" (a device without a logical address of its own).
pub const LA_BROADCAST: u8 = 15;

/// A CEC frame: header byte (initiator << 4 | destination), opcode, operands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    /// Logical address of the sender (0–15).
    pub initiator: u8,
    /// Logical address of the receiver (0–15; [`LA_BROADCAST`] for everyone).
    pub destination: u8,
    /// The opcode (see [`op`]); `None` for a poll (header only).
    pub opcode: Option<u8>,
    /// Operands; at most 14 bytes fit in a CEC frame.
    pub operands: Vec<u8>,
}

impl Message {
    /// A message with an opcode.
    pub fn new(initiator: u8, destination: u8, opcode: u8, operands: &[u8]) -> Self {
        Message { initiator, destination, opcode: Some(opcode), operands: operands.to_vec() }
    }

    /// Parses a frame as received; `None` if it is empty.
    pub fn from_bytes(b: &[u8]) -> Option<Self> {
        let h = *b.first()?;
        Some(Message {
            initiator: h >> 4,
            destination: h & 0xf,
            opcode: b.get(1).copied(),
            operands: b.get(2..).map(<[u8]>::to_vec).unwrap_or_default(),
        })
    }

    /// The frame as sent: header byte, then opcode and operands (nothing more
    /// for a poll). Addresses above 15 are truncated to 4 bits.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut v = vec![(self.initiator << 4) | (self.destination & 0xf)];
        if let Some(o) = self.opcode {
            v.push(o);
            v.extend_from_slice(&self.operands);
        }
        v
    }

    /// Whether the message is addressed to everyone.
    pub fn is_broadcast(&self) -> bool {
        self.destination == LA_BROADCAST
    }

    /// First two operands as a physical address.
    pub fn phys_addr(&self) -> Option<u16> {
        Some(u16::from_be_bytes([*self.operands.first()?, *self.operands.get(1)?]))
    }
}

/// A physical address as two operand bytes (big-endian).
pub fn pa_bytes(pa: u16) -> [u8; 2] {
    pa.to_be_bytes()
}

/// A physical address in the usual dotted form, e.g. `1.0.0.0`.
pub fn pa_string(pa: u16) -> String {
    format!("{}.{}.{}.{}", pa >> 12, (pa >> 8) & 0xf, (pa >> 4) & 0xf, pa & 0xf)
}

/// Vendor IDs (IEEE OUIs) in `<Device Vendor ID>` and `<Vendor Command
/// With ID>`.
pub mod vendor {
    /// Panasonic (VIERA Link).
    pub const PANASONIC: u32 = 0x00_8045;
}

/// The `<Vendor Command>` a Panasonic TV wants from a device before its
/// remote's keys go to it, beyond the play keys (the bytes that libcec
/// sends, its "capabilities").
pub const PANASONIC_CAPABILITIES: [u8; 12] = [0x10, 0x02, 0xff, 0xff, 0x00, 0x05, 0x05, 0x45, 0x55, 0x5c, 0x58, 0x32];

/// The vendor ID at the start of `operands` (`<Device Vendor ID>`,
/// `<Vendor Command With ID>`).
fn vendor_id(operands: &[u8]) -> Option<u32> {
    match operands {
        [a, b, c, ..] => Some(u32::from_be_bytes([0, *a, *b, *c])),
        _ => None,
    }
}

/// A Panasonic TV's own word on its power: it sends no `<Standby>` but
/// broadcasts `<Vendor Command With ID>` 0x008045 with 0x20 0x01 when it
/// goes to standby and 0x20 0x00 when it comes on (0x06 0x05: on, too).
/// `Some(true)`: on.
pub fn panasonic_power(m: &Message) -> Option<bool> {
    if m.initiator != LA_TV || m.opcode != Some(op::VENDOR_COMMAND_WITH_ID) {
        return None;
    }
    if vendor_id(&m.operands) != Some(vendor::PANASONIC) {
        return None;
    }
    match m.operands.get(3..5)? {
        [0x20, 0x00] | [0x06, 0x05] => Some(true),
        [0x20, 0x01] => Some(false),
        _ => None,
    }
}

/// A device's power state, as in `<Report Power Status>`. Serialised in
/// snake case (`on`, `standby`, `to_on`, `to_standby`, `unknown`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PowerStatus {
    /// On.
    On,
    /// In standby.
    Standby,
    /// Going from standby to on.
    ToOn,
    /// Going from on to standby.
    ToStandby,
    /// A value the specification does not define.
    Unknown,
}

impl PowerStatus {
    /// The state for the operand of `<Report Power Status>`.
    pub fn from_byte(b: u8) -> Self {
        match b {
            0 => PowerStatus::On,
            1 => PowerStatus::Standby,
            2 => PowerStatus::ToOn,
            3 => PowerStatus::ToStandby,
            _ => PowerStatus::Unknown,
        }
    }
    /// Whether the device is on or going on.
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
    ActiveSource {
        /// Physical address of the new active source.
        phys_addr: u16,
        /// Whether that is the player, or a device the player is plugged
        /// into (see [`BusState::other_source`]).
        ours: bool,
    },
    /// A `<Standby>` was received from `from` (to us or broadcast).
    Standby {
        /// Logical address of the sender.
        from: u8,
    },
    /// The TV selected our input (`<Set Stream Path>` to our address).
    StreamPathToUs,
    /// Our physical address changed (hotplug); `None` = invalid.
    AddressChanged(Option<u16>),
    /// A remote-control key was pressed (RC passthrough from the TV).
    Key(u8),
    /// A key the TV passes on in its maker's own code (`<Vendor Remote
    /// Button Down>`): the operands as sent.
    VendorKey(Vec<u8>),
    /// The key pressed last was released (not every TV says so).
    KeyReleased,
    /// The TV said who made it (`<Device Vendor ID>`, or a `<Vendor Command
    /// With ID>` of its own), the first time or a different one.
    TvVendor(u32),
}

/// What we know about the bus, kept up to date from received messages.
#[derive(Debug, Clone, Default)]
pub struct BusState {
    /// Our physical address; `None` while the TV gives none (it is off and
    /// drops hotplug, or the cable is out).
    pub phys_addr: Option<u16>,
    /// Our logical address (a Playback device: 4, 8 or 11); `None` until one
    /// is claimed.
    pub log_addr: Option<u8>,
    /// Physical address of the device the TV shows, if known.
    pub active_source: Option<u16>,
    /// The last active source seen, kept when the TV goes to standby (it
    /// usually comes back on that input) and when nobody answers.
    pub last_route: Option<u16>,
    /// The TV's power state, as last reported or inferred from its messages.
    pub tv_power: Option<PowerStatus>,
    /// We show something that wants keys (a guide, teletext, an information
    /// page): told the TV with `<Menu Status>`, so that it passes the
    /// remote's keys on.
    pub menu_active: bool,
    /// Who made the TV (its vendor ID, see [`vendor`]), once it said so.
    pub tv_vendor: Option<u32>,
    /// What the TV last asked of our menu (`<Menu Request>` activate or
    /// deactivate), until it comes on or selects us again.
    pub menu_by_tv: Option<bool>,
    /// Whether the audio system plays the TV's sound, as it said last.
    pub system_audio: Option<bool>,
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
    /// The TV's vendor ID, with an event the first time or when it differs.
    fn learn_tv_vendor(&mut self, id: u32, events: &mut Vec<BusEvent>) {
        if self.tv_vendor != Some(id) {
            self.tv_vendor = Some(id);
            events.push(BusEvent::TvVendor(id));
        }
    }

    /// Whether we tell the TV that a menu of ours is shown (`<Menu
    /// Status>`): while [`BusState::menu_active`], and else as the TV last
    /// asked. A Panasonic TV passes its remote's keys only to a device with
    /// a menu shown, so for one it is shown by default (as libcec does for
    /// every TV).
    pub fn menu_shown(&self) -> bool {
        self.menu_active || self.menu_by_tv.unwrap_or(self.tv_vendor == Some(vendor::PANASONIC))
    }

    /// Whether we are the active source, as far as known.
    pub fn we_are_active(&self) -> bool {
        self.phys_addr.is_some() && self.active_source == self.phys_addr
    }

    /// Whether the active source is known, and is not the player (nor a
    /// device in front of it, as for [`other_source`](Self::other_source)).
    pub fn shows_other(&self) -> bool {
        self.active_source.is_some_and(|pa| !self.leads_to_us(pa))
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
            // `1.1.0.0`) leads to the player.
            op::ROUTING_CHANGE => {
                if m.operands.len() >= 4 {
                    let pa = u16::from_be_bytes([m.operands[2], m.operands[3]]);
                    self.active_source = Some(pa);
                    events.push(BusEvent::ActiveSource { phys_addr: pa, ours: self.leads_to_us(pa) });
                }
            }
            // A receiver or soundbar with inputs says which one it shows:
            // the player's, then the player is shown. Others are left
            // alone, as before: a soundbar may announce its input when it
            // wakes with the TV, without the TV showing it.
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
            // The TV's maker: some need to be answered in their own way.
            op::DEVICE_VENDOR_ID => {
                if m.initiator == LA_TV
                    && let Some(id) = vendor_id(&m.operands)
                {
                    self.learn_tv_vendor(id, &mut events);
                }
            }
            op::VENDOR_COMMAND_WITH_ID if m.initiator == LA_TV && vendor_id(&m.operands).is_some() => {
                let id = vendor_id(&m.operands).unwrap_or_default();
                self.learn_tv_vendor(id, &mut events);
                match panasonic_power(m) {
                    Some(true) if self.tv_power != Some(PowerStatus::On) => {
                        self.tv_power = Some(PowerStatus::On);
                        events.push(BusEvent::TvPower(PowerStatus::On));
                    }
                    // Its standby, as with `<Standby>`.
                    Some(false) => {
                        self.tv_power = Some(PowerStatus::Standby);
                        self.active_source = None;
                        events.push(BusEvent::TvPower(PowerStatus::Standby));
                        events.push(BusEvent::Standby { from: LA_TV });
                    }
                    _ => {}
                }
                // A Panasonic TV asking for the capabilities this way.
                if id == vendor::PANASONIC && !m.is_broadcast() && m.operands.get(3..5) == Some(&[0x10, 0x01][..]) {
                    replies.push(reply(op::VENDOR_COMMAND, &PANASONIC_CAPABILITIES));
                }
            }
            // A Panasonic TV asking for the capabilities.
            op::VENDOR_COMMAND
                if m.initiator == LA_TV
                    && !m.is_broadcast()
                    && self.tv_vendor == Some(vendor::PANASONIC)
                    && m.operands.starts_with(&[0x10, 0x01]) =>
            {
                replies.push(reply(op::VENDOR_COMMAND, &PANASONIC_CAPABILITIES));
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
                // The TV asks us to activate (0) or deactivate (1) our menu,
                // or what it is (2).
                match m.operands.first() {
                    Some(0) => self.menu_by_tv = Some(true),
                    Some(1) => self.menu_by_tv = Some(false),
                    _ => {}
                }
                // 0: activated (a menu on screen), 1: deactivated.
                replies.push(reply(op::MENU_STATUS, &[u8::from(!self.menu_shown())]));
            }
            op::USER_CONTROL_PRESSED => {
                if let Some(&k) = m.operands.first() {
                    events.push(BusEvent::Key(k));
                }
            }
            op::VENDOR_REMOTE_BUTTON_DOWN if !m.operands.is_empty() => {
                events.push(BusEvent::VendorKey(m.operands.clone()));
            }
            op::USER_CONTROL_RELEASED | op::VENDOR_REMOTE_BUTTON_UP => events.push(BusEvent::KeyReleased),
            op::SET_SYSTEM_AUDIO_MODE | op::SYSTEM_AUDIO_MODE_STATUS => {
                if let (LA_AUDIO_SYSTEM, Some(&on)) = (m.initiator, m.operands.first()) {
                    self.system_audio = Some(on != 0);
                }
            }
            // Messages we see but need not answer.
            op::FEATURE_ABORT
            | op::REPORT_PHYSICAL_ADDR
            | op::SET_OSD_NAME
            | op::REPORT_AUDIO_STATUS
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
        // The TV on again, or showing us: our menu as by default again.
        if events.iter().any(|e| matches!(e, BusEvent::TvPower(PowerStatus::On) | BusEvent::StreamPathToUs)) {
            self.menu_by_tv = None;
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
    fn system_audio() {
        let mut s = state();
        for (from, on, after) in [(5, 1, Some(true)), (0, 0, Some(true)), (5, 0, Some(false))] {
            let (r, e) = s.handle(&Message::new(from, 15, op::SET_SYSTEM_AUDIO_MODE, &[on]));
            assert!(r.is_empty() && e.is_empty());
            assert_eq!(s.system_audio, after);
        }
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
    fn panasonic_power_and_capabilities() {
        let mut s = state();
        let raw = |b: &[u8]| Message::from_bytes(b).unwrap();
        // Coming on: a vendor command with ID, broadcast (no <Standby> to go off).
        let (r, e) = s.handle(&raw(&[0x0f, 0xa0, 0x00, 0x80, 0x45, 0x20, 0x00, 0x00]));
        assert!(r.is_empty());
        assert_eq!(e, vec![BusEvent::TvVendor(vendor::PANASONIC), BusEvent::TvPower(PowerStatus::On)]);
        assert_eq!(s.tv_vendor, Some(vendor::PANASONIC));
        // Going to standby.
        let (r, e) = s.handle(&raw(&[0x0f, 0xa0, 0x00, 0x80, 0x45, 0x20, 0x01, 0x10]));
        assert!(r.is_empty());
        assert_eq!(e, vec![BusEvent::TvPower(PowerStatus::Standby), BusEvent::Standby { from: LA_TV }]);
        assert_eq!(s.tv_power, Some(PowerStatus::Standby));
        assert_eq!(panasonic_power(&raw(&[0x0f, 0xa0, 0x00, 0x80, 0x45, 0x20, 0x01, 0x10])), Some(false));
        assert_eq!(panasonic_power(&raw(&[0x0f, 0xa0, 0x00, 0x80, 0x45, 0x06, 0x05])), Some(true));
        // Another maker's vendor command says nothing about power.
        assert_eq!(panasonic_power(&raw(&[0x0f, 0xa0, 0x00, 0x00, 0xf0, 0x20, 0x01])), None);
        // Asked for the capabilities, either way: the bytes go to the TV.
        let caps = Message::new(4, 0, op::VENDOR_COMMAND, &PANASONIC_CAPABILITIES);
        let (r, _) = s.handle(&raw(&[0x04, 0x89, 0x10, 0x01, 0x05]));
        assert_eq!(r, vec![caps.clone()]);
        assert_eq!(caps.to_bytes().len(), 14);
        let (r, _) = s.handle(&raw(&[0x04, 0xa0, 0x00, 0x80, 0x45, 0x10, 0x01, 0x05]));
        assert_eq!(r, vec![caps]);
        // <Device Vendor ID> from the TV, the same maker: no event again.
        let (_, e) = s.handle(&raw(&[0x0f, 0x87, 0x00, 0x80, 0x45]));
        assert!(e.is_empty());
        // Another TV maker: a vendor command to us is refused as before.
        let mut s = state();
        let (_, e) = s.handle(&raw(&[0x0f, 0x87, 0x00, 0x00, 0xf0]));
        assert_eq!(e, vec![BusEvent::TvVendor(0x0000f0)]);
        let (r, _) = s.handle(&raw(&[0x04, 0x89, 0x10, 0x01, 0x05]));
        assert_eq!(r, vec![Message::new(4, 0, op::FEATURE_ABORT, &[0x89, ABORT_UNRECOGNIZED_OP])]);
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
        assert_eq!((s.other_source(), s.shows_other()), (None, false), "nothing known");
        s.handle(&Message::new(0, 15, op::ACTIVE_SOURCE, &[0x40, 0x00]));
        s.handle(&Message::new(0, 15, op::STANDBY, &[]));
        // The TV comes back on the player's input (its own remote): no one
        // else is known.
        assert_eq!((s.active_source, s.other_source()), (None, None));
        assert!(!s.shows_other());
        s.handle(&Message::new(8, 15, op::ACTIVE_SOURCE, &[0x10, 0x00]));
        assert!(s.shows_other());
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
        // A key in the TV maker's own code: reported, not refused.
        let (r, e) = s.handle(&Message::new(0, 4, op::VENDOR_REMOTE_BUTTON_DOWN, &[0x12, 0x34]));
        assert_eq!((r, e), (vec![], vec![BusEvent::VendorKey(vec![0x12, 0x34])]));
        let (r, e) = s.handle(&Message::new(0, 4, op::VENDOR_REMOTE_BUTTON_UP, &[]));
        assert_eq!((r, e), (vec![], vec![BusEvent::KeyReleased]));
        let (r, e) = s.handle(&Message::new(0, 4, op::USER_CONTROL_RELEASED, &[]));
        assert_eq!((r, e), (vec![], vec![BusEvent::KeyReleased]));
        // The menu status follows prmpd's guide on the TV.
        let (r, _) = s.handle(&Message::new(0, 4, op::MENU_REQUEST, &[2]));
        assert_eq!(r, vec![Message::new(4, 0, op::MENU_STATUS, &[1])]);
        s.menu_active = true;
        let (r, _) = s.handle(&Message::new(0, 4, op::MENU_REQUEST, &[2]));
        assert_eq!(r, vec![Message::new(4, 0, op::MENU_STATUS, &[0])]);
    }

    #[test]
    fn panasonic_menu_shown_by_default() {
        let mut s = state();
        let query = Message::new(0, 4, op::MENU_REQUEST, &[2]);
        s.handle(&Message::new(0, 15, op::DEVICE_VENDOR_ID, &[0x00, 0x80, 0x45]));
        assert!(s.menu_shown());
        let (r, _) = s.handle(&query);
        assert_eq!(r, vec![Message::new(4, 0, op::MENU_STATUS, &[0])]);
        // The TV deactivates it: so until it selects us again.
        let (r, _) = s.handle(&Message::new(0, 4, op::MENU_REQUEST, &[1]));
        assert_eq!(r, vec![Message::new(4, 0, op::MENU_STATUS, &[1])]);
        assert!(!s.menu_shown());
        s.menu_active = true; // prmpd's guide on the TV
        assert!(s.menu_shown());
        s.menu_active = false;
        s.handle(&Message::new(0, 15, op::SET_STREAM_PATH, &[0x40, 0x00]));
        assert!(s.menu_shown());
        // The TV activates it (any TV).
        let mut s = state();
        assert!(!s.menu_shown());
        let (r, _) = s.handle(&Message::new(0, 4, op::MENU_REQUEST, &[0]));
        assert_eq!(r, vec![Message::new(4, 0, op::MENU_STATUS, &[0])]);
    }
}
