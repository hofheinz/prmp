//! prmpctl: the player from the command line, over prmpd's local admin
//! socket ([`client`]).
//!
//! Run as root or as the daemon's user (the socket is mode 0600).
//!
//! The commands follow a few rules, so that one known is all known:
//! - A part of the player with things in it is a command of its own
//!   (`videos`, `recordings`, `playlists` …; also in the singular). Alone it
//!   lists them.
//! - `list`, `add`, `edit`, `move`, `remove` (also `delete`), `play`,
//!   `import` and `export` mean the same everywhere. `show` and `hide` are
//!   about the TV's screen.
//! - What starts something on the TV has `--force`, and says what plays.
//! - `on` and `off` are written so.

// The doc comments of the commands are also their --help texts, which name
// configuration sections as [section]: not links.
#![allow(rustdoc::broken_intra_doc_links)]

use clap::{Parser, Subcommand};
use client::Player;
use std::path::PathBuf;

mod client;
mod devices;
mod info;
mod keys;
mod lights;
mod music;
mod online;
mod photos;
mod playback;
mod radio;
mod recordings;
mod text;
mod times;
mod tv;
mod videos;
mod web;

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
#[command(version, about = "The prmp media player from the command line")]
struct Args {
    /// prmpd's admin socket (default: the socket of a prmpd started by this
    /// user, if there is one, else the system service's /run/prmp/admin.sock).
    #[arg(long, env = "PRMP_ADMIN_SOCKET", default_value_os_t = default_socket())]
    socket: PathBuf,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    #[command(flatten)]
    Playback(playback::Cmd),
    /// The video library: list it, play from it, details and metadata files.
    #[command(visible_alias = "video")]
    Videos {
        #[command(subcommand)]
        cmd: Option<videos::Cmd>,
    },
    /// Live TV: the channels, the guide, teletext ([live_tv] enabled = true).
    #[command(visible_alias = "tv")]
    LiveTv {
        #[command(subcommand)]
        cmd: Option<tv::Cmd>,
    },
    /// Recordings of live TV ([recordings] folder): list them, plan, cancel,
    /// remove, play.
    #[command(visible_alias = "recording")]
    Recordings {
        #[command(subcommand)]
        cmd: Option<recordings::Cmd>,
    },
    /// Online videos: YouTube and other sites through yt-dlp
    /// ([online_video] enabled = true).
    #[command(subcommand)]
    Online(online::Cmd),
    /// Internet radio: the favourites, search the radio-browser.info
    /// directory, play stations ([radio] enabled = true).
    Radio {
        #[command(subcommand)]
        cmd: Option<radio::Cmd>,
    },
    /// Web pages on the TV: the saved pages, open, full screen ([web]
    /// enabled = true).
    Web {
        #[command(subcommand)]
        cmd: Option<web::Cmd>,
    },
    /// Information pages on the TV: weather, football, fuel prices,
    /// motorways ([info_pages] enabled = true). Set up in the app.
    Info {
        #[command(subcommand)]
        cmd: Option<info::Cmd>,
    },
    /// Photos: the albums and folders, and slideshows on the TV ([photos]
    /// enabled = true).
    #[command(visible_alias = "photo")]
    Photos {
        #[command(subcommand)]
        cmd: Option<photos::Cmd>,
    },
    /// Music playlists.
    #[command(visible_alias = "playlist")]
    Playlists {
        #[command(subcommand)]
        cmd: Option<music::PlaylistCmd>,
    },
    /// Pictures of artists: download them from Wikimedia Commons (by the
    /// MusicBrainz ID) into the metadata folder. Needs [downloads] enabled.
    #[command(subcommand, visible_alias = "artist")]
    Artists(music::ArtistCmd),
    /// Rescan the music, video and photo libraries (or only one of them).
    Rescan {
        #[arg(value_enum, default_value = "all")]
        what: music::Library,
    },
    /// Lights: atmospheres, routines, diagnostics and tests of the music
    /// lights.
    #[command(subcommand)]
    Lights(lights::Cmd),
    /// The keys of remote controls, the TV's and the player's own: what
    /// they do, what they can do, and assigning them. Without a command:
    /// the keys assigned.
    #[command(visible_alias = "key")]
    Keys {
        #[command(subcommand)]
        cmd: Option<keys::Cmd>,
    },
    /// Press a key, as on a remote control: e.g. `press 5`, `press ok`,
    /// `press red_long` (`prmpctl keys names` lists them).
    Press { key: String },
    /// Do what a key can be assigned to, e.g. `do channel:Arte`, `do
    /// lights_off` (`prmpctl keys actions` lists the actions).
    Do { action: String },
    /// Pair a new app: shows a QR code and a code to type in. The first
    /// device becomes admin, later ones control, unless --role says otherwise.
    Pair {
        #[arg(long, value_enum)]
        role: Option<devices::Role>,
    },
    /// The paired devices: list them, change a role, remove one.
    #[command(visible_alias = "device")]
    Devices {
        #[command(subcommand)]
        cmd: Option<devices::Cmd>,
    },
}

fn main() -> anyhow::Result<()> {
    // `prmpctl status | head -3`: printing panics once the reader has seen
    // enough. End quietly instead, as other commands do. (Not by the signal
    // SIGPIPE: that would end it, too, when prmpd closes a connection.)
    let report = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |p| {
        let text = p.payload().downcast_ref::<String>().map_or("", |s| s);
        if text.starts_with("failed printing to stdout") && text.contains("Broken pipe") {
            std::process::exit(0);
        }
        report(p);
    }));
    let args = Args::parse();
    let p = Player { socket: args.socket };
    match args.cmd {
        Cmd::Playback(c) => playback::run(&p, c),
        Cmd::Videos { cmd } => videos::run(&p, cmd.unwrap_or(videos::Cmd::List { words: Vec::new() })),
        Cmd::LiveTv { cmd } => tv::run(&p, cmd.unwrap_or(tv::Cmd::List)),
        Cmd::Recordings { cmd } => recordings::run(&p, cmd.unwrap_or(recordings::Cmd::List)),
        Cmd::Online(c) => online::run(&p, c),
        Cmd::Radio { cmd } => radio::run(&p, cmd.unwrap_or(radio::Cmd::Favourites { cmd: None })),
        Cmd::Web { cmd } => web::run(&p, cmd.unwrap_or(web::Cmd::List)),
        Cmd::Info { cmd } => info::run(&p, cmd.unwrap_or(info::Cmd::List)),
        Cmd::Photos { cmd } => photos::run(&p, cmd.unwrap_or(photos::Cmd::List)),
        Cmd::Playlists { cmd } => music::playlists(&p, cmd.unwrap_or(music::PlaylistCmd::List)),
        Cmd::Artists(c) => music::artists(&p, c),
        Cmd::Rescan { what } => music::rescan(&p, what),
        Cmd::Lights(c) => lights::run(&p, c),
        Cmd::Keys { cmd } => keys::run(&p, cmd.unwrap_or(keys::Cmd::List)),
        Cmd::Press { key } => keys::press(&p, &key),
        Cmd::Do { action } => keys::act(&p, &action),
        Cmd::Pair { role } => devices::pair(&p, role),
        Cmd::Devices { cmd } => devices::run(&p, cmd.unwrap_or(devices::Cmd::List)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands() {
        <Args as clap::CommandFactory>::command().debug_assert();
        let ok = |line: &str| Args::try_parse_from(line.split(' ')).is_ok();
        for line in [
            "prmpctl live-tv teletext 100 --channel 3",
            "prmpctl live-tv teletext show 100 --mix",
            "prmpctl live-tv teletext hide",
            "prmpctl live-tv guide show --illustrated --at 20:15",
            "prmpctl videos view zoom fill",
            "prmpctl videos view",
            "prmpctl seek -1:00",
            "prmpctl volume 40",
            "prmpctl devices role 3 admin",
            "prmpctl recordings delete 3",
        ] {
            assert!(ok(line), "{line}");
        }
        for line in
            ["prmpctl volume 400", "prmpctl videos view zoom", "prmpctl info show 0", "prmpctl live-tv move 3 0"]
        {
            assert!(!ok(line), "{line}");
        }
    }
}
