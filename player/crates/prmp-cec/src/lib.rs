//! HDMI-CEC for prmp, using the Linux kernel CEC API directly (`/dev/cecN`
//! ioctls). No libcec (GPL) and no external tools: messages are sent and
//! received in-process, so there is no per-command start-up delay.
//!
//! [`Cec::open`] claims a Playback logical address (CEC 1.4, remote-control
//! passthrough allowed) as the device's exclusive follower, so that the
//! messages for the player come to it (the kernel itself answers basic
//! queries such as `<Give Physical Address>`), and starts a receive thread. [`msg`] holds
//! the messages and [`BusState`], the bus logic without any I/O: what is
//! known about the bus, how to answer each message, and which
//! [`BusEvent`]s the player should react to.
//!
//! TVs that want more than the specification: a Panasonic TV gets the
//! player answering as a Panasonic device, with the vendor command it
//! needs before it passes on its remote's keys, and its own message for
//! standby is understood ([`msg::panasonic_power`]).
//!
//! Addresses: logical addresses are 0–15 ([`LA_TV`], [`LA_AUDIO_SYSTEM`],
//! [`LA_BROADCAST`]); physical addresses are `u16` with one nibble per
//! level, `0x1000` = `1.0.0.0` ([`pa_string`]). Needs read and write
//! access to the device; the kernel's CEC support (e.g. vc4-hdmi on a
//! Raspberry Pi) does the bus timing.

#![warn(missing_docs)]

pub mod device;
pub mod msg;
mod sys;

pub use device::{Cec, Error, EventFn, Result};
pub use msg::{
    BusEvent, BusState, LA_AUDIO_SYSTEM, LA_BROADCAST, LA_TV, Message, PowerStatus, key, op, pa_string, vendor,
};
