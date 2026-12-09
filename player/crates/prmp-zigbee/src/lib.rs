//! A small Zigbee coordinator: prmpd drives a deCONZ stick (ConBee II or
//! III) itself, without Zigbee2MQTT and an MQTT broker. It forms its own
//! network, lets devices join, finds out what they are, switches, dims and
//! colours lights (one by one or as Zigbee groups), binds remotes to
//! groups, and reports remote buttons.
//!
//! Layers: [`proto`] (the stick's serial protocol), [`zcl`] (Zigbee
//! messages), [`link`] (talking to the stick), [`net`] (the network).

pub mod diag;
pub mod link;
pub mod net;
pub mod proto;
pub mod serial;
pub mod sim;
pub mod zcl;

pub use net::{Config, Delivery, Event, GroupRec, NetError, Network, Node, NodeKind};
