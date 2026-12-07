//! The stick's serial port: found under /dev/serial/by-id, opened raw at
//! 115200 baud.

use nix::fcntl::{OFlag, open};
use nix::sys::stat::Mode;
use nix::sys::termios::{self, BaudRate, ControlFlags, SetArg, SpecialCharacterIndices};
use std::fs::File;
use std::path::{Path, PathBuf};

/// A deCONZ stick (ConBee, RaspBee) by its stable name; the real device path.
pub fn find() -> Option<PathBuf> {
    let dir = std::fs::read_dir("/dev/serial/by-id").ok()?;
    let mut found: Vec<PathBuf> = dir
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            let n = p.file_name().and_then(|n| n.to_str()).unwrap_or("").to_ascii_lowercase();
            n.contains("conbee") || n.contains("raspbee") || n.contains("dresden")
        })
        .collect();
    found.sort();
    found.into_iter().find_map(|p| std::fs::canonicalize(p).ok())
}

/// Open the port raw (8N1, no flow control) at 115200 baud: for reading
/// and for writing.
pub fn open_port(path: &Path) -> std::io::Result<(File, File)> {
    let fd = open(path, OFlag::O_RDWR | OFlag::O_NOCTTY | OFlag::O_CLOEXEC, Mode::empty())?;
    let mut t = termios::tcgetattr(&fd)?;
    termios::cfmakeraw(&mut t);
    termios::cfsetspeed(&mut t, BaudRate::B115200)?;
    t.control_flags |= ControlFlags::CLOCAL | ControlFlags::CREAD;
    t.control_flags &= !(ControlFlags::CRTSCTS | ControlFlags::CSTOPB | ControlFlags::PARENB);
    // Reads return after 0.5 s without data (so the reader can stop).
    t.control_chars[SpecialCharacterIndices::VMIN as usize] = 0;
    t.control_chars[SpecialCharacterIndices::VTIME as usize] = 5;
    termios::tcsetattr(&fd, SetArg::TCSANOW, &t)?;
    termios::tcflush(&fd, termios::FlushArg::TCIOFLUSH)?;
    let f = File::from(fd);
    let w = f.try_clone()?;
    Ok((f, w))
}
