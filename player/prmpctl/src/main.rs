//! prmpctl: talks to prmpd over its local admin socket.
//!
//! Run as root or as the daemon's user (the socket is mode 0600).

use anyhow::{Context, bail};
use clap::{Parser, Subcommand};
use serde_json::Value;
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// A user's prmpd: `$XDG_RUNTIME_DIR/prmp/admin.sock` or
/// `$XDG_STATE_HOME/prmp/admin.sock` (as prmpd chooses), if it exists.
fn default_socket() -> PathBuf {
    let env = |v: &str| std::env::var_os(v).map(PathBuf::from).filter(|p| p.is_absolute());
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let candidates = [
        env("XDG_RUNTIME_DIR").map(|d| d.join("prmp/admin.sock")),
        env("XDG_STATE_HOME").or_else(|| home.map(|h| h.join(".local/state"))).map(|d| d.join("prmp/admin.sock")),
    ];
    candidates.into_iter().flatten().find(|p| p.exists()).unwrap_or_else(|| "/run/prmp/admin.sock".into())
}

#[derive(Parser)]
#[command(version, about = "Administer the prmp player daemon")]
struct Args {
    /// prmpd admin socket (default: the socket of a prmpd started by this
    /// user, if there is one, else the system service's /run/prmp/admin.sock).
    #[arg(long, env = "PRMP_ADMIN_SOCKET", default_value_os_t = default_socket())]
    socket: PathBuf,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Show player, library scan and network status.
    Status,
    /// Pair a new app: shows a QR code and a code to type in. The first
    /// device becomes admin, later ones control, unless --role says otherwise.
    Pair {
        #[arg(long, value_enum)]
        role: Option<RoleArg>,
    },
    /// List paired devices.
    Devices,
    /// Change a paired device's role (see `devices` for the ids).
    Role {
        id: i64,
        #[arg(value_enum)]
        role: RoleArg,
    },
    /// Revoke a paired device (it must pair again).
    Revoke { id: i64 },
    /// Rescan the music and video libraries (or only one of them).
    Rescan {
        #[arg(value_enum, default_value = "all")]
        what: RescanArg,
    },
    /// Music playlists (without a command: list them).
    #[command(visible_alias = "playlists")]
    Playlist {
        #[command(subcommand)]
        cmd: Option<PlaylistCmd>,
    },
    /// Live TV channels ([live_tv] enabled = true).
    #[command(subcommand, name = "live-tv", alias = "tv")]
    LiveTv(TvCmd),
    // Earlier names, still accepted.
    #[command(hide = true)]
    Import {
        file: PathBuf,
        #[arg(long)]
        name: Option<String>,
    },
    #[command(hide = true)]
    Export { id: i64, file: Option<PathBuf> },
}

#[derive(Subcommand)]
enum PlaylistCmd {
    /// List the playlists.
    List,
    /// Import an M3U/M3U8 playlist (paths relative to the music library,
    /// absolute paths under it, or ending in Artist_Album/file).
    Import {
        file: PathBuf,
        /// Playlist name (default: from the file, or the file name).
        #[arg(long)]
        name: Option<String>,
    },
    /// Export a playlist as M3U8 (to standard output without a file).
    Export { id: i64, file: Option<PathBuf> },
}

#[derive(Clone, Copy, clap::ValueEnum)]
enum RescanArg {
    All,
    Music,
    Video,
}

#[derive(Subcommand)]
enum TvCmd {
    /// Replace the channel list with an M3U playlist's channels (channels
    /// already known keep their settings).
    Import { file: PathBuf },
    /// List the channels.
    #[command(visible_alias = "channels")]
    List,
}

/// Admin devices may also manage the other paired devices.
#[derive(Clone, Copy, clap::ValueEnum)]
enum RoleArg {
    Admin,
    Control,
}

impl RoleArg {
    fn as_str(self) -> &'static str {
        match self {
            RoleArg::Admin => "admin",
            RoleArg::Control => "control",
        }
    }
}

/// Minimal HTTP/1.1 request over the Unix socket.
fn request(socket: &PathBuf, method: &str, path: &str) -> anyhow::Result<Value> {
    request_with(socket, method, path, &[])
}

fn request_with(socket: &PathBuf, method: &str, path: &str, body: &[u8]) -> anyhow::Result<Value> {
    let mut s = UnixStream::connect(socket).with_context(|| {
        format!("cannot connect to {} (is prmpd running? are you root or the prmp user?)", socket.display())
    })?;
    s.set_read_timeout(Some(Duration::from_secs(30)))?;
    write!(
        s,
        "{method} {path} HTTP/1.1\r\nHost: prmpd\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    )?;
    s.write_all(body)?;
    let mut resp = Vec::new();
    s.read_to_end(&mut resp)?;
    let text = String::from_utf8_lossy(&resp);
    let (head, body) = text.split_once("\r\n\r\n").context("malformed response")?;
    let status: u16 = head.split_whitespace().nth(1).and_then(|c| c.parse().ok()).context("malformed status line")?;
    let body =
        if head.to_ascii_lowercase().contains("transfer-encoding: chunked") { dechunk(body) } else { body.to_string() };
    if !(200..300).contains(&status) {
        bail!("{status}: {}", body.trim());
    }
    Ok(serde_json::from_str(&body).unwrap_or(Value::String(body)))
}

fn percent_encode(s: &str) -> String {
    s.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

fn dechunk(mut s: &str) -> String {
    let mut out = String::new();
    while let Some((len, rest)) = s.split_once("\r\n") {
        let Ok(n) = usize::from_str_radix(len.trim(), 16) else { break };
        if n == 0 || rest.len() < n {
            break;
        }
        out.push_str(&rest[..n]);
        s = rest[n..].trim_start_matches("\r\n");
    }
    out
}

fn print_qr(data: &str) -> anyhow::Result<()> {
    let code = qrcode::QrCode::with_error_correction_level(data.as_bytes(), qrcode::EcLevel::L)?;
    let w = code.width();
    let colors = code.to_colors();
    let dark = |x: i64, y: i64| -> bool {
        x >= 0
            && y >= 0
            && (x as usize) < w
            && (y as usize) < w
            && colors[y as usize * w + x as usize] == qrcode::Color::Dark
    };
    // Two modules per character row, with a quiet zone of 2; light-on-dark
    // terminals are handled by drawing the light modules.
    let q = 2i64;
    let mut y = -q;
    while y < w as i64 + q {
        let mut line = String::new();
        for x in -q..w as i64 + q {
            line.push(match (dark(x, y), dark(x, y + 1)) {
                (true, true) => ' ',
                (true, false) => '▄',
                (false, true) => '▀',
                (false, false) => '█',
            });
        }
        println!("{line}");
        y += 2;
    }
    Ok(())
}

fn main() -> anyhow::Result<()> {
    let args = Args::parse();
    match args.cmd {
        Cmd::Status => {
            let s = request(&args.socket, "GET", "/admin/status")?;
            println!("{}", serde_json::to_string_pretty(&s)?);
        }
        Cmd::Devices => {
            let d = request(&args.socket, "GET", "/admin/devices")?;
            let list = d["devices"].as_array().cloned().unwrap_or_default();
            if list.is_empty() {
                println!("No paired devices.");
            }
            for dev in list {
                println!(
                    "{:>4}  {:<8} {}  (last seen: {})",
                    dev["id"],
                    dev["role"].as_str().unwrap_or("?"),
                    dev["name"].as_str().unwrap_or("?"),
                    dev["last_seen"].as_i64().map(|t| format!("{t} (unix time)")).unwrap_or_else(|| "never".into())
                );
            }
        }
        Cmd::Role { id, role } => {
            request(&args.socket, "PUT", &format!("/admin/devices/{id}?role={}", role.as_str()))?;
            println!("Device {id} is now {}.", role.as_str());
        }
        Cmd::Revoke { id } => {
            request(&args.socket, "DELETE", &format!("/admin/devices/{id}"))?;
            println!("Device {id} revoked.");
        }
        Cmd::Rescan { what } => {
            let what = match what {
                RescanArg::All => "all",
                RescanArg::Music => "music",
                RescanArg::Video => "video",
            };
            let r = request(&args.socket, "POST", &format!("/admin/rescan?what={what}"))?;
            let list = |k: &str| {
                r[k].as_array().map(|a| a.iter().filter_map(|v| v.as_str()).collect::<Vec<_>>().join(" and "))
            };
            println!("Rescan started: {}.", list("started").unwrap_or_default());
            if let Some(b) = list("busy").filter(|b| !b.is_empty()) {
                println!("Already scanning: {b}.");
            }
        }
        Cmd::Playlist { cmd: None | Some(PlaylistCmd::List) } => {
            let p = request(&args.socket, "GET", "/admin/api/playlists")?;
            let list = p["playlists"].as_array().cloned().unwrap_or_default();
            if list.is_empty() {
                println!("No playlists.");
            }
            for pl in list {
                println!("{:>4}  {:>5} tracks  {}", pl["id"], pl["length"], pl["name"].as_str().unwrap_or("?"));
            }
        }
        Cmd::Playlist { cmd: Some(PlaylistCmd::Import { file, name }) } | Cmd::Import { file, name } => {
            let data = std::fs::read(&file).with_context(|| format!("cannot read {}", file.display()))?;
            let name = name.or_else(|| {
                let text = String::from_utf8_lossy(&data);
                let named = text.lines().any(|l| l.trim().starts_with("#PLAYLIST:"));
                (!named).then(|| file.file_stem().map(|s| s.to_string_lossy().into_owned())).flatten()
            });
            let query = name.map(|n| format!("?name={}", percent_encode(&n))).unwrap_or_default();
            let r = request_with(&args.socket, "POST", &format!("/admin/api/playlists/import{query}"), &data)?;
            let pl = &r["playlist"];
            println!(
                "Imported \"{}\" (playlist {}): {} entries, {} not found in the music library.",
                pl["name"].as_str().unwrap_or("?"),
                pl["id"],
                pl["length"],
                r["missing"]
            );
        }
        Cmd::LiveTv(TvCmd::Import { file }) => {
            let data = std::fs::read(&file).with_context(|| format!("cannot read {}", file.display()))?;
            let r = request_with(&args.socket, "POST", "/admin/api/tv/channels/import", &data)?;
            println!(
                "Imported {} channels ({} known before, {} removed, {} entries skipped).",
                r["channels"], r["kept"], r["removed"], r["skipped"]
            );
        }
        Cmd::LiveTv(TvCmd::List) => {
            let r = request(&args.socket, "GET", "/admin/api/tv/channels")?;
            let list = r["channels"].as_array().cloned().unwrap_or_default();
            if list.is_empty() {
                println!("No channels; import a playlist with: prmpctl live-tv import FILE");
            }
            for c in list {
                let number = match c["number"].as_u64() {
                    Some(0) | None => "  -".to_string(),
                    Some(n) => format!("{n:>3}"),
                };
                let hidden = if c["hidden"].as_bool() == Some(true) { "  (hidden)" } else { "" };
                println!(
                    "{number}  {}{hidden}  {}",
                    c["name"].as_str().unwrap_or("?"),
                    c["url"].as_str().unwrap_or("")
                );
            }
        }
        Cmd::Playlist { cmd: Some(PlaylistCmd::Export { id, file }) } | Cmd::Export { id, file } => {
            let r = request(&args.socket, "GET", &format!("/admin/api/playlists/{id}/m3u8"))?;
            let text = r.as_str().context("unexpected response")?;
            match file {
                Some(f) => std::fs::write(&f, text).with_context(|| format!("cannot write {}", f.display()))?,
                None => print!("{text}"),
            }
        }
        Cmd::Pair { role } => {
            let before =
                request(&args.socket, "GET", "/admin/devices")?["devices"].as_array().map(|a| a.len()).unwrap_or(0);
            let query = role.map(|r| format!("?role={}", r.as_str())).unwrap_or_default();
            let p = request(&args.socket, "POST", &format!("/admin/pair{query}"))?;
            let uri = p["uri"].as_str().context("no uri")?;
            println!("Scan this code with the prmp app:\n");
            print_qr(uri)?;
            let code = p["code"].as_str().unwrap_or("");
            println!("\nOr enter manually:");
            println!(
                "  Address:  {}",
                p["addresses"].as_array().and_then(|a| a.first()).and_then(|v| v.as_str()).unwrap_or("?")
            );
            println!("  Port:     {}", p["port"]);
            println!("  Code:     {} {}", &code[..code.len() / 2], &code[code.len() / 2..]);
            println!("  Check that the app shows this fingerprint: {}", p["fingerprint_short"].as_str().unwrap_or(""));
            println!("  New device role: {}", p["role"].as_str().unwrap_or("?"));
            let minutes = p["expires_minutes"].as_u64().unwrap_or(5);
            println!("\nWaiting for the app (valid for {minutes} minutes, Ctrl-C to stop waiting)…");
            let deadline = Instant::now() + Duration::from_secs(minutes * 60 + 5);
            while Instant::now() < deadline {
                std::thread::sleep(Duration::from_secs(1));
                let st = request(&args.socket, "GET", "/admin/status")?;
                if st["pairing_active"].as_bool() != Some(true) {
                    let after = request(&args.socket, "GET", "/admin/devices")?["devices"]
                        .as_array()
                        .cloned()
                        .unwrap_or_default();
                    if after.len() > before {
                        let d = after.last().unwrap();
                        println!("Paired: \"{}\" (device {}).", d["name"].as_str().unwrap_or("?"), d["id"]);
                    } else {
                        println!("Pairing ended without a new device (expired or too many wrong codes).");
                    }
                    return Ok(());
                }
            }
            println!("Pairing code expired.");
        }
    }
    Ok(())
}
