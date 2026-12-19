//! A small Zigbee coordinator: prmpd drives a deCONZ stick (ConBee II or
//! III) itself, without Zigbee2MQTT and an MQTT broker. It forms its own
//! network, lets devices join, finds out what they are, switches, dims and
//! colours lights (one by one or as Zigbee groups), binds remotes to
//! groups, and reports remote buttons.
//!
//! Layers: [`proto`] (the stick's serial protocol), [`zcl`] (Zigbee
//! messages), [`link`] (talking to the stick), [`net`] (the network).
//! [`serial`] finds and opens the port, [`diag`] counts deliveries, and
//! [`sim`] is a simulated stick for tests.
//!
//! The entry point is [`Network::start`]: it loads the store file and
//! keeps (re)connecting to the stick every 10 s. Lights and groups are
//! addressed by name with Zigbee2MQTT `set` payloads ([`Network::set`]),
//! so prmp-lights treats this and Zigbee2MQTT alike; what happens is
//! reported as [`Event`]s.
//!
//! Contracts:
//! - A Tokio runtime is needed. Each connection also runs two OS threads
//!   for the serial port.
//! - The serial device must be readable and writable by prmpd
//!   (115200 baud, 8N1, no flow control).
//! - The store file holds the network key (128 bits, random). It is
//!   written atomically with mode 0600; losing it means pairing every
//!   device again.
//! - Brightness is 0–254 and colour temperature in mireds, as in ZCL and
//!   Zigbee2MQTT; times are in seconds unless a name says otherwise.
//! - Frames are sent with network-layer security. Devices join with the
//!   well-known Zigbee 3.0 trust centre link key, so joining should be
//!   opened only while pairing.

#![warn(missing_docs)]

pub mod diag;
pub mod link;
pub mod net;
pub mod proto;
pub mod serial;
pub mod sim;
pub mod zcl;

pub use net::{Config, Delivery, Event, GroupRec, NetError, Network, Node, NodeKind};
