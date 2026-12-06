//! HDMI-CEC for prmp, using the Linux kernel CEC API directly (`/dev/cecN`
//! ioctls). No libcec (GPL) and no external tools: messages are sent and
//! received in-process, so there is no per-command start-up delay.

pub mod device;
pub mod msg;
mod sys;

pub use device::{Cec, Error, EventFn, Result};
pub use msg::{BusEvent, BusState, LA_AUDIO_SYSTEM, LA_BROADCAST, LA_TV, Message, PowerStatus, key, op, pa_string};
