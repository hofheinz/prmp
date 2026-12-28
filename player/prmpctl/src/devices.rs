//! Pairing, and the paired devices.

use crate::client::Player;
use crate::text::{list, list_or, s, texts, when, word};
use anyhow::bail;
use serde_json::json;
use std::time::{Duration, Instant};

#[derive(clap::Subcommand)]
pub enum Cmd {
    /// List them.
    List,
    /// Change a device's role.
    Role {
        id: i64,
        #[arg(value_enum)]
        role: Role,
    },
    /// Remove a device (it must pair again to use the player).
    #[command(visible_alias = "delete")]
    Remove { id: i64 },
}

/// Admin devices may also manage the other paired devices.
#[derive(Clone, Copy, clap::ValueEnum)]
pub enum Role {
    Admin,
    Control,
}

pub fn run(p: &Player, cmd: Cmd) -> anyhow::Result<()> {
    match cmd {
        Cmd::List => {
            for d in list_or(&p.get("/devices")?, "devices", "No paired devices.") {
                let seen = if d["last_seen"].is_i64() { when(&d["last_seen"]) } else { "never".into() };
                println!("{:>4}  {:<8} {}  (last seen: {seen})", d["id"], s(&d["role"]), s(&d["name"]));
            }
        }
        Cmd::Role { id, role } => {
            p.put(&format!("/devices/{id}"), json!({"role": word(role)}))?;
            println!("Device {id} is now {}.", word(role));
        }
        Cmd::Remove { id } => {
            p.delete(&format!("/devices/{id}"))?;
            println!("Device {id} removed.");
        }
    }
    Ok(())
}

pub fn pair(p: &Player, role: Option<Role>) -> anyhow::Result<()> {
    let before = list(&p.get("/devices")?, "devices").len();
    let r = p.post("/pairing", json!({"role": role.map(word)}))?;
    println!("Scan this code with the prmp app:\n");
    print_qr(s(&r["uri"]))?;
    let code = r["code"].as_str().unwrap_or("");
    let (a, b) = code.split_at(code.len() / 2);
    println!("\nOr enter manually:");
    println!("  Address:  {}", texts(&r, "addresses").first().unwrap_or(&"?"));
    println!("  Port:     {}", r["port"]);
    println!("  Code:     {a} {b}");
    println!("  Check that the app shows this fingerprint: {}", s(&r["fingerprint_short"]));
    println!("  New device role: {}", s(&r["role"]));
    println!("\nOr, on a computer with prmp Photos, paste this link into its pairing window:");
    println!("  {}", s(&r["uri"]));
    let minutes = r["expires_minutes"].as_u64().unwrap_or(5);
    println!("\nWaiting for the app (valid for {minutes} minutes, Ctrl-C to stop waiting)…");
    let deadline = Instant::now() + Duration::from_secs(minutes * 60 + 5);
    while Instant::now() < deadline {
        std::thread::sleep(Duration::from_secs(1));
        if p.get("/pairing")?["active"] == true {
            continue;
        }
        let r = p.get("/devices")?;
        return match list(&r, "devices") {
            now if now.len() > before => {
                let d = &now[now.len() - 1];
                println!("Paired: \"{}\" (device {}).", s(&d["name"]), d["id"]);
                Ok(())
            }
            _ => bail!("pairing ended without a new device (expired or too many wrong codes)"),
        };
    }
    bail!("the pairing code expired");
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
