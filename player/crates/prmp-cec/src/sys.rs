//! Linux CEC userspace API (`linux/cec.h`): structures and ioctls.

#![allow(dead_code)]

pub const CEC_MAX_MSG_SIZE: usize = 16;
pub const CEC_MAX_LOG_ADDRS: usize = 4;

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct CecMsg {
    pub tx_ts: u64,
    pub rx_ts: u64,
    pub len: u32,
    pub timeout: u32,
    pub sequence: u32,
    pub flags: u32,
    pub msg: [u8; CEC_MAX_MSG_SIZE],
    pub reply: u8,
    pub rx_status: u8,
    pub tx_status: u8,
    pub tx_arb_lost_cnt: u8,
    pub tx_nack_cnt: u8,
    pub tx_low_drive_cnt: u8,
    pub tx_error_cnt: u8,
}

#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct CecCaps {
    pub driver: [u8; 32],
    pub name: [u8; 32],
    pub available_log_addrs: u32,
    pub capabilities: u32,
    pub version: u32,
}

impl Default for CecCaps {
    fn default() -> Self {
        CecCaps { driver: [0; 32], name: [0; 32], available_log_addrs: 0, capabilities: 0, version: 0 }
    }
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct CecLogAddrs {
    pub log_addr: [u8; CEC_MAX_LOG_ADDRS],
    pub log_addr_mask: u16,
    pub cec_version: u8,
    pub num_log_addrs: u8,
    pub vendor_id: u32,
    pub flags: u32,
    pub osd_name: [u8; 15],
    pub primary_device_type: [u8; CEC_MAX_LOG_ADDRS],
    pub log_addr_type: [u8; CEC_MAX_LOG_ADDRS],
    pub all_device_types: [u8; CEC_MAX_LOG_ADDRS],
    pub features: [[u8; 12]; CEC_MAX_LOG_ADDRS],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct CecEventStateChange {
    pub phys_addr: u16,
    pub log_addr_mask: u16,
    pub have_conn_info: u16,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub union CecEventPayload {
    pub state_change: CecEventStateChange,
    pub lost_msgs: u32,
    pub raw: [u32; 16],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct CecEvent {
    pub ts: u64,
    pub event: u32,
    pub flags: u32,
    pub payload: CecEventPayload,
}

impl Default for CecEvent {
    fn default() -> Self {
        CecEvent { ts: 0, event: 0, flags: 0, payload: CecEventPayload { raw: [0; 16] } }
    }
}

// Capabilities
pub const CEC_CAP_PHYS_ADDR: u32 = 1 << 0;
pub const CEC_CAP_LOG_ADDRS: u32 = 1 << 1;
pub const CEC_CAP_TRANSMIT: u32 = 1 << 2;
pub const CEC_CAP_PASSTHROUGH: u32 = 1 << 3;
pub const CEC_CAP_RC: u32 = 1 << 4;
pub const CEC_CAP_CONNECTOR_INFO: u32 = 1 << 8;

// Modes
pub const CEC_MODE_INITIATOR: u32 = 0x1;
pub const CEC_MODE_EXCL_INITIATOR: u32 = 0x2;
pub const CEC_MODE_FOLLOWER: u32 = 0x10;
pub const CEC_MODE_EXCL_FOLLOWER: u32 = 0x20;

// Logical address types
pub const CEC_LOG_ADDR_TYPE_PLAYBACK: u8 = 3;
pub const CEC_OP_PRIM_DEVTYPE_PLAYBACK: u8 = 4;
pub const CEC_OP_ALL_DEVTYPE_PLAYBACK: u8 = 0x10;
pub const CEC_LOG_ADDRS_FL_ALLOW_UNREG_FALLBACK: u32 = 1 << 0;
pub const CEC_LOG_ADDRS_FL_ALLOW_RC_PASSTHRU: u32 = 1 << 1;
pub const CEC_OP_CEC_VERSION_1_4: u8 = 5;
pub const CEC_OP_CEC_VERSION_2_0: u8 = 6;
pub const CEC_VENDOR_ID_NONE: u32 = 0xffff_ffff;
pub const CEC_PHYS_ADDR_INVALID: u16 = 0xffff;
pub const CEC_LOG_ADDR_INVALID: u8 = 0xff;
pub const CEC_LOG_ADDR_UNREGISTERED: u8 = 15;
pub const CEC_LOG_ADDR_BROADCAST: u8 = 15;

// Transmit/receive status
pub const CEC_TX_STATUS_OK: u8 = 1 << 0;
pub const CEC_TX_STATUS_ARB_LOST: u8 = 1 << 1;
pub const CEC_TX_STATUS_NACK: u8 = 1 << 2;
pub const CEC_TX_STATUS_LOW_DRIVE: u8 = 1 << 3;
pub const CEC_TX_STATUS_ERROR: u8 = 1 << 4;
pub const CEC_TX_STATUS_MAX_RETRIES: u8 = 1 << 5;
pub const CEC_TX_STATUS_ABORTED: u8 = 1 << 6;
pub const CEC_TX_STATUS_TIMEOUT: u8 = 1 << 7;
pub const CEC_RX_STATUS_OK: u8 = 1 << 0;
pub const CEC_RX_STATUS_TIMEOUT: u8 = 1 << 1;
pub const CEC_RX_STATUS_FEATURE_ABORT: u8 = 1 << 2;
pub const CEC_RX_STATUS_ABORTED: u8 = 1 << 3;

// Events
pub const CEC_EVENT_STATE_CHANGE: u32 = 1;
pub const CEC_EVENT_LOST_MSGS: u32 = 2;

nix::ioctl_readwrite!(adap_g_caps, b'a', 0, CecCaps);
nix::ioctl_read!(adap_g_phys_addr, b'a', 1, u16);
nix::ioctl_read!(adap_g_log_addrs, b'a', 3, CecLogAddrs);
nix::ioctl_readwrite!(adap_s_log_addrs, b'a', 4, CecLogAddrs);
nix::ioctl_readwrite!(transmit, b'a', 5, CecMsg);
nix::ioctl_readwrite!(receive, b'a', 6, CecMsg);
nix::ioctl_readwrite!(dqevent, b'a', 7, CecEvent);
nix::ioctl_read!(g_mode, b'a', 8, u32);
nix::ioctl_write_ptr!(s_mode, b'a', 9, u32);

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::size_of;

    #[test]
    fn struct_sizes_match_kernel() {
        assert_eq!(size_of::<CecMsg>(), 56);
        assert_eq!(size_of::<CecCaps>(), 76);
        assert_eq!(size_of::<CecLogAddrs>(), 92);
        assert_eq!(size_of::<CecEvent>(), 80);
    }

    #[test]
    fn ioctl_numbers_match_kernel() {
        // Values from linux/cec.h on 64-bit Linux (_IOWR('a', 5, struct cec_msg) etc.).
        assert_eq!(nix::request_code_readwrite!(b'a', 5, size_of::<CecMsg>()) as u64, 0xc038_6105);
        assert_eq!(nix::request_code_readwrite!(b'a', 0, size_of::<CecCaps>()) as u64, 0xc04c_6100);
        assert_eq!(nix::request_code_readwrite!(b'a', 4, size_of::<CecLogAddrs>()) as u64, 0xc05c_6104);
        assert_eq!(nix::request_code_write!(b'a', 9, size_of::<u32>()) as u64, 0x4004_6109);
    }
}
