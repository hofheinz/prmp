//! prmpctl: talks to prmpd over its local admin socket.
//!
//! Run as root or as the daemon's user (the socket is mode 0600).
//!
//! Protocol: one plain HTTP/1.1 request per connection over the Unix
//! socket (`Connection: close`, 120 s to answer), see [`request_with`].
//! The admin socket's own routes (`/admin/status`, `/admin/pair`,
//! `/admin/devices`, `/admin/rescan`) answer errors as plain text; the
//! app's API under `/admin/api/…` (without device checks) answers them as
//! `{"error": code, "message": text}`. Both are shown. `docs/API.md` lists
//! the routes.

// The doc comments of the commands are also their --help texts, which name
// configuration sections as [section]: not links.
#![allow(rustdoc::broken_intra_doc_links)]

use anyhow::{Context, bail};
use clap::{Parser, Subcommand};
use serde_json::Value;
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::{Duration, Instant};

mod control;
mod keys;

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
    /// Play: continue what is paused, or start the queue (as the app's play
    /// button). Films, channels, recordings and stations have their own
    /// commands to start them.
    Play {
        /// Switch the TV to the player even if it shows another input.
        #[arg(long)]
        force: bool,
    },
    /// Pause.
    Pause,
    /// Play or pause, whatever plays.
    Toggle {
        /// Switch the TV to the player even if it shows another input.
        #[arg(long)]
        force: bool,
    },
    /// Stop whatever plays (music, video, live TV, radio).
    Stop,
    /// The next track, chapter, episode, channel or station.
    Next,
    /// The previous one (or back to the start).
    Previous,
    /// Jump to a position (1:23:45, 83:12, 90 for seconds) or by some time
    /// (+30, -1:00, +5m).
    Seek {
        #[arg(allow_hyphen_values = true)]
        position: String,
    },
    /// Louder, quieter, or mute (again: sound on).
    Volume {
        #[arg(value_enum)]
        cmd: VolumeArg,
    },
    /// Switch the TV on (showing the player), to standby, or the other way
    /// round, by HDMI-CEC. What plays stops or pauses when it goes off, as
    /// with the TV's own remote.
    TvPower {
        #[arg(value_enum)]
        cmd: PowerArg,
    },
    /// Recordings of live TV ([recordings] folder): list them (without a
    /// command), plan, cancel, delete, play.
    #[command(visible_alias = "recording")]
    Recordings {
        #[command(subcommand)]
        cmd: Option<RecCmd>,
    },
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
    /// Remove a paired device (it must pair again to use the player).
    #[command(name = "remove", visible_alias = "revoke")]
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
    /// Lights: music diagnostics and tests, atmospheres.
    #[command(subcommand)]
    Lights(LightsCmd),
    /// The video library.
    #[command(subcommand)]
    Video(VideoCmd),
    /// Live TV channels ([live_tv] enabled = true).
    #[command(subcommand, name = "live-tv", alias = "tv")]
    LiveTv(TvCmd),
    /// Online videos: YouTube and other sites through yt-dlp
    /// ([online_video] enabled = true).
    #[command(subcommand)]
    Online(OnlineCmd),
    /// Internet radio: search the radio-browser.info directory, play
    /// stations, manage the favourites ([radio] enabled = true).
    #[command(subcommand)]
    Radio(RadioCmd),
    /// Web pages on the TV: the saved pages, open, full screen ([web]
    /// enabled = true).
    #[command(subcommand)]
    Web(WebCmd),
    /// Information pages on the TV: weather, football, fuel prices,
    /// motorways ([info_pages] enabled = true). Set up in the app.
    #[command(subcommand)]
    Info(InfoCmd),
    /// The keys of remote controls, the TV's and the player's own: what
    /// they do, what they can do, and assigning them. Without a command:
    /// the keys assigned.
    Keys {
        #[command(subcommand)]
        cmd: Option<keys::KeysCmd>,
    },
    /// Do what a key can be assigned to, e.g. `do channel:Arte`, `do
    /// lights_off` (`prmpctl keys actions` lists the actions).
    Do { action: String },
    /// Press a key, as on a remote control: e.g. `press 5`, `press ok`,
    /// `press red_long` (`prmpctl keys names` lists them).
    Press { key: String },
    /// Pictures of artists: download them from Wikimedia Commons (by the
    /// MusicBrainz ID) into the metadata folder. Needs [downloads] enabled.
    #[command(subcommand)]
    Artist(ArtistCmd),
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

#[derive(Clone, Copy, clap::ValueEnum)]
enum VolumeArg {
    Up,
    Down,
    Mute,
}

#[derive(Clone, Copy, clap::ValueEnum)]
enum PowerArg {
    On,
    Off,
    Toggle,
}

#[derive(Subcommand)]
enum RecCmd {
    /// List the recordings: planned, running, done (newest first).
    List,
    /// Plan a recording. From the guide: the next programme on CHANNEL whose
    /// title has the words given, or without words the programme on at --at
    /// (default: now). Any stretch of time, also without a guide: --for or
    /// --until (from --at, default now). The extra minutes before and after
    /// ([recordings]) are added by the player.
    ///
    /// Times: now, +30m, 20:15 (the next 20:15), "tomorrow 20:15",
    /// "2026-12-24 20:15", "24.12. 20:15". Lengths: 90m, 1h30m, 1:30.
    #[command(visible_alias = "schedule")]
    Add {
        /// The channel: its number, its name, or a part of the name.
        channel: String,
        /// Words of the programme's title (or subtitle) in the guide.
        title: Vec<String>,
        /// The programme on at this time, or the first with the title from
        /// then; with --for or --until, the start.
        #[arg(long)]
        at: Option<String>,
        /// Record until this time (a stretch of time, not a programme).
        #[arg(long, conflicts_with = "length")]
        until: Option<String>,
        /// Record this long (a stretch of time, not a programme).
        #[arg(long = "for", value_name = "LENGTH")]
        length: Option<String>,
        /// The recording's name (default: the programme's title; for a
        /// stretch of time the words given, else the channel's name).
        #[arg(long)]
        name: Option<String>,
    },
    /// Cancel a planned recording, or end a running one (what it got is kept).
    Cancel { id: i64 },
    /// Delete a recording and its file.
    Delete { id: i64 },
    /// Play a recording on the TV, from where it was left.
    Play {
        id: i64,
        /// From the start.
        #[arg(long)]
        from_start: bool,
        /// Switch the TV to the player even if it shows another input.
        #[arg(long)]
        force: bool,
    },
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

#[derive(Subcommand)]
enum VideoCmd {
    /// List the films, series discs and video files with their ids, or
    /// those whose title has the words given.
    List { words: Vec<String> },
    /// Play a video on the TV (its id from `list`), from where it was left.
    Play {
        id: i64,
        /// From the start.
        #[arg(long)]
        from_start: bool,
        /// A disc's title (default: the main title, or the next episode).
        #[arg(long)]
        title: Option<i64>,
        /// Switch the TV to the player even if it shows another input.
        #[arg(long)]
        force: bool,
    },
    /// Write a metadata file (NAME.prmp.toml) for each video into the
    /// metadata folder's export/, which mirrors the video library. Next to
    /// the videos they replace .nfo files.
    #[command(name = "export-metadata")]
    ExportMetadata {
        /// Only this video (its id in the player's API).
        #[arg(long)]
        id: Option<i64>,
        /// Then copy the files next to the videos (prmpctl does that, with
        /// your rights; prmpd never writes to the library).
        #[arg(long)]
        to_library: bool,
    },
    /// Download the details of one film or series now (Wikidata,
    /// Wikipedia, TVmaze for a series' episodes) and keep them in the
    /// metadata folder. Needs [downloads] enabled = true.
    Lookup {
        /// The video's id in the player's API.
        id: i64,
        /// The IMDb ID to look it up by (default: the video's).
        #[arg(long)]
        imdb: Option<String>,
        /// Language of the texts (de, en, …; English where there are none).
        #[arg(long, default_value = "en")]
        lang: String,
    },
    /// Download the details of every film and series with an IMDb ID but
    /// no details yet, one after the other, and show the progress.
    #[command(name = "lookup-missing")]
    LookupMissing {
        #[arg(long, default_value = "en")]
        lang: String,
        /// Stop a running job instead.
        #[arg(long)]
        cancel: bool,
    },
    /// Search Wikidata for films and series by title (to find the IMDb ID
    /// of a video that has none).
    Search {
        title: String,
        #[arg(long, default_value = "en")]
        lang: String,
    },
    /// Switch the picture of the playing video (film, TV, online video) off,
    /// the sound playing on, or on again (without on/off: show it). Off stays
    /// off for the next episode, video or channel until switched on again or
    /// the video ends.
    Picture {
        #[arg(value_enum)]
        state: Option<OnOff>,
    },
    /// Subtitles at the start of a video, for all apps (without a choice:
    /// show it): off, only forced ones (parts in another language), or on.
    /// `[mpv] subtitle_languages` chooses the track.
    Subtitles {
        #[arg(value_enum)]
        mode: Option<SubtitleMode>,
    },
    /// The display mode for videos, for all apps (without a choice: show it
    /// and the TV's modes): "auto" follows each video's frame rate, in 1080p
    /// or larger for larger videos; a mode such as 1920x1080@50.00 is used
    /// for every video.
    Mode { mode: Option<String> },
    /// When black bars (letterbox, windowbox) are removed by themselves,
    /// for all apps (without a choice: show it): never, always (videos
    /// decoded in software) or only for DVDs.
    Bars {
        #[arg(value_enum)]
        when: Option<BlackBars>,
    },
    /// Change a picture setting of the playing video: deinterlace (off,
    /// auto, on), aspect (auto, 16:9, 4:3, 1.85:1, 2.35:1), zoom (normal,
    /// bars, fill), quality (fast, normal, high); "cycle" takes the next.
    View {
        #[arg(value_enum)]
        setting: ViewSetting,
        value: String,
    },
}

#[derive(Clone, Copy, clap::ValueEnum)]
enum BlackBars {
    Never,
    Always,
    Dvd,
}

#[derive(Clone, Copy, clap::ValueEnum)]
enum ViewSetting {
    Deinterlace,
    Aspect,
    Zoom,
    Quality,
}

#[derive(Clone, Copy, clap::ValueEnum)]
enum SubtitleMode {
    Off,
    Forced,
    On,
}

#[derive(Subcommand)]
enum LightsCmd {
    /// What happens to the light commands: music analysis, dropped
    /// commands, Zigbee deliveries per device and recent problems.
    Diag {
        /// Count afresh first.
        #[arg(long)]
        reset: bool,
        /// Show it again every 2 seconds.
        #[arg(long)]
        watch: bool,
    },
    /// Play clicks and change the lights with them, then show the results:
    /// sync (a flash per second for a minute: change the lead in the app
    /// until flash and click coincide) or rate (1 to 8 changes per second:
    /// does the light follow?). The rate test flickers.
    Test {
        #[arg(value_enum)]
        kind: TestArg,
    },
    /// Atmospheres: a room's lights drift slowly through a palette, without
    /// music (without a command: the palettes and what runs where).
    Atmosphere {
        #[command(subcommand)]
        cmd: Option<AtmosphereCmd>,
    },
    /// Routines: a wake-up light, going to sleep, or a scene, atmosphere or
    /// off at a time (without a command: the routines, their next run and
    /// what runs now). Routines are made in the app.
    Routines {
        #[command(subcommand)]
        cmd: Option<RoutineCmd>,
    },
}

#[derive(Subcommand)]
enum RoutineCmd {
    /// The routines, their next run and what runs now.
    List,
    /// Start a routine now (by name or ID), whether its lights are on or not.
    Start { routine: String },
    /// Try a routine: a fade in 30 seconds (else 10 seconds of the scene,
    /// atmosphere or off), then the lights are put back as they were.
    Try { routine: String },
    /// Stop a routine under way: the lights stay as they are (after a try
    /// they are put back).
    Stop { routine: String },
    /// Skip a routine's next run.
    Skip {
        routine: String,
        /// Run it after all (undo the skip).
        #[arg(long)]
        undo: bool,
    },
}

#[derive(Subcommand)]
enum AtmosphereCmd {
    /// The palettes, and the atmosphere running in each room.
    List,
    /// Start (or change) the atmosphere in a room (by name or ID) with a
    /// palette (by name or ID); speed and levels default to the palette's.
    Start {
        room: String,
        palette: String,
        /// How fast the lights change: 0 (very slow: every 60 s) to 1 (very
        /// fast: every 2 s); 0.32, 0.53 and 0.73 are a change every 20, 10
        /// and 5 s.
        #[arg(long, value_parser = speed_arg)]
        speed: Option<f64>,
        /// The highest brightness, 1 to 254.
        #[arg(long)]
        brightness: Option<u8>,
        /// How far the lights dim in between, 0 to 1.
        #[arg(long)]
        depth: Option<f64>,
    },
    /// Stop the atmosphere in a room (the lights stay as they are).
    Stop { room: String },
    /// Bring back the palettes prmp comes with: deleted ones return, changed
    /// ones are reset (your own palettes stay).
    Restore,
}

/// An atmosphere's speed: a number from 0 to 1.
fn speed_arg(s: &str) -> Result<f64, String> {
    match s.parse::<f64>() {
        Ok(x) if (0.0..=1.0).contains(&x) => Ok(x),
        _ => Err("a number from 0 (very slow) to 1 (very fast)".into()),
    }
}

#[derive(Clone, Copy, PartialEq, clap::ValueEnum)]
enum TestArg {
    Sync,
    Rate,
    Stop,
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
    /// already known keep their settings), or with --add add those not in
    /// it yet at its end (e.g. a FRITZ!Box Cable's tvhd.m3u to the
    /// broadcasters' own streams). An http(s) address instead of a file is
    /// downloaded by the player (with [downloads] enabled).
    Import {
        /// The playlist file, or its http:// or https:// address.
        file: PathBuf,
        /// Add to the list instead of replacing it.
        #[arg(long)]
        add: bool,
    },
    /// List the channels: place in the list, channel number ("-": hidden),
    /// name, stream address.
    #[command(visible_alias = "channels")]
    List,
    /// Add one channel by its stream address (udp://, rtp://, rtsp://,
    /// http:// or https://).
    Add {
        name: String,
        url: String,
        /// Its place in the list, from 1 (default: at the end).
        #[arg(long)]
        at: Option<usize>,
        #[arg(long)]
        group: Option<String>,
        /// The channel's id in the programme guide (else it is paired by name).
        #[arg(long)]
        guide_id: Option<String>,
        /// The address of its logo (http or https).
        #[arg(long)]
        logo: Option<String>,
    },
    /// Change a channel (its number, name or part of the name): give what
    /// changes; "" removes a group, guide id or logo.
    Edit {
        channel: String,
        #[arg(long)]
        name: Option<String>,
        #[arg(long)]
        url: Option<String>,
        #[arg(long)]
        group: Option<String>,
        #[arg(long)]
        guide_id: Option<String>,
        #[arg(long)]
        logo: Option<String>,
    },
    /// Move a channel to another place in the list (from 1).
    Move { channel: String, place: usize },
    /// Take a channel out of the list.
    #[command(visible_alias = "rm")]
    Remove { channel: String },
    /// Hide a channel (skipped when switching, no number).
    Hide { channel: String },
    /// Show a hidden channel again.
    Show { channel: String },
    /// Watch a channel: its number, its name, or a part of the name.
    #[command(alias = "watch")]
    Play {
        channel: String,
        /// Switch the TV to the player even if it shows another input.
        #[arg(long)]
        force: bool,
    },
    /// Back to the channel watched before (again: back and forth).
    Previous {
        /// Switch the TV to the player even if it shows another input.
        #[arg(long)]
        force: bool,
    },
    /// A channel's programmes from the guide, from now on.
    #[command(visible_alias = "programs")]
    Programmes {
        channel: String,
        /// How many hours ahead.
        #[arg(long, default_value_t = 24)]
        hours: u32,
    },
    /// The programme guide: where it comes from, when it was fetched
    /// (without a command: show that).
    Guide {
        #[command(subcommand)]
        cmd: Option<GuideCmd>,
    },
    /// The guide on the TV screen, as from the remote: open, close, toggle,
    /// or a key: up, down, page-up, page-down, left, right, evening (20:15,
    /// then the evening after), day-back, day-forward, ok, info (the
    /// details of the programme chosen), record (the programme chosen, or
    /// no longer), channel (on to the next view: all channels, the channel
    /// chosen, with pictures), back. The keys go to the guide that is open.
    /// The list needs a channel on: opening it starts the one watched last.
    Screen {
        #[arg(value_enum, default_value = "toggle")]
        key: ScreenKey,
        /// Open or toggle the illustrated guide instead of the list.
        #[arg(long)]
        illustrated: bool,
    },
    /// Teletext of the channel playing (or --channel): print a page (the
    /// broadcaster's first without one), or show it on the TV.
    #[command(visible_alias = "text")]
    Teletext {
        page: Option<u16>,
        #[arg(long)]
        channel: Option<String>,
        #[arg(long)]
        sub: Option<u16>,
        /// Show the page on the TV (over the channel playing).
        #[arg(long, conflicts_with = "hide")]
        show: bool,
        /// With --show: over the picture instead of on black.
        #[arg(long, requires = "show")]
        mix: bool,
        /// Close teletext on the TV.
        #[arg(long)]
        hide: bool,
    },
}

#[derive(Clone, Copy, clap::ValueEnum)]
enum ScreenKey {
    Open,
    Close,
    Toggle,
    Up,
    Down,
    PageUp,
    PageDown,
    Left,
    Right,
    Ok,
    Info,
    Evening,
    DayBack,
    DayForward,
    Channel,
    Record,
    Back,
}

#[derive(Subcommand)]
enum GuideCmd {
    /// Where the guide comes from, its schedule and the last update.
    Show,
    /// Set the guide's address (XMLTV, http or https, plain or .gz) and
    /// whether the player fetches it again by itself.
    Set {
        /// The address; "" removes it (then the player fetches no guide).
        url: Option<String>,
        /// Fetch again by itself whenever the guide is older than the interval.
        #[arg(long, value_enum)]
        auto: Option<OnOff>,
        /// The interval in hours (3 to 168).
        #[arg(long)]
        every: Option<u32>,
        /// Details for the ARD channels (and arte, 3sat, KiKA, phoenix,
        /// ZDFinfo, ZDFneo) from the ARD programme guide, on top.
        #[arg(long, value_enum)]
        ard: Option<OnOff>,
        /// Details for channels of a FRITZ!Box Cable from the guide the
        /// broadcasters send in the cable signal.
        #[arg(long, value_enum)]
        dvb: Option<OnOff>,
        /// The player fetches the guide's pictures ahead of time and makes
        /// them small, so that they show at once in the app.
        #[arg(long, value_enum)]
        small_images: Option<OnOff>,
        /// So only for the first so many channels of the list (30 unless
        /// set; 0: all). Pictures of the others follow when they are looked
        /// at.
        #[arg(long, value_name = "N")]
        small_images_channels: Option<u32>,
    },
    /// What the cable signal of CHANNEL (a FRITZ!Box channel) carries of
    /// the broadcasters' guide: tunes its transponder for up to about a
    /// minute and a quarter and lists the services with their programmes.
    Dvb {
        /// The channel's number, id or name.
        channel: String,
    },
    /// Fetch the guide now and wait for the result.
    Update,
    /// Programmes on now or to come with all WORDS in their title,
    /// subtitle or description, on the channels not hidden; those found
    /// only by their description come last.
    Search {
        #[arg(required = true)]
        words: Vec<String>,
        /// Number of results (1–500).
        #[arg(long, default_value_t = 50)]
        limit: u32,
    },
    /// The guide's channels (as read at its last update), with the
    /// player's channels each is paired with; only those whose id or name
    /// contains WORDS, if given. Pair one by hand with
    /// `prmpctl live-tv edit CHANNEL --guide-id ID`.
    Channels { words: Vec<String> },
}

#[derive(Clone, Copy, clap::ValueEnum)]
enum OnOff {
    On,
    Off,
}

#[derive(Subcommand)]
enum OnlineCmd {
    /// Search (YouTube) and list the results: videos, or playlists; or
    /// the broadcasters' Mediatheken.
    Search {
        /// What to look for. In the Mediatheken also `!ard` (channel),
        /// `#tatort` (topic), `+word` (title), `*word` (description), `>40`
        /// and `<90` (minutes); quote `!` and `>` in the shell.
        #[arg(required = true, num_args = 1..)]
        query: Vec<String>,
        /// Number of results (1–50; default: [online_video] search_results).
        #[arg(long)]
        limit: Option<u32>,
        /// Search playlists (as channels publish them) instead of videos.
        #[arg(long, conflicts_with = "mediathek")]
        playlists: bool,
        /// Search the public broadcasters' Mediatheken (ARD, ZDF, arte,
        /// 3sat, ORF, SRF and more), newest first.
        #[arg(long)]
        mediathek: bool,
    },
    /// Keep an online playlist (its address) as one of the player's
    /// playlists; `update` fetches it anew later.
    Save {
        /// The playlist's address (http or https).
        url: String,
        /// The name (default: the online playlist's title).
        #[arg(long)]
        name: Option<String>,
    },
    /// Fetch a playlist kept with `save` anew from its online playlist.
    Update {
        /// The playlist (see `prmpctl online playlists`).
        id: i64,
    },
    /// Play a video (or all videos of an online playlist) on the TV, or
    /// one of the player's online playlists (--playlist).
    Play {
        /// The video's or playlist's address (http or https).
        #[arg(required_unless_present = "playlist")]
        url: Option<String>,
        /// One of the player's playlists (see `prmpctl online playlists`).
        #[arg(long, conflicts_with = "url")]
        playlist: Option<i64>,
        /// Start with this entry of the playlist (from 1).
        #[arg(long, default_value_t = 1)]
        entry: usize,
        /// From the start, not from where it was left.
        #[arg(long)]
        from_start: bool,
        /// Take the TV over even if it shows another input.
        #[arg(long)]
        force: bool,
    },
    /// List the favourites.
    #[command(visible_alias = "favorites")]
    Favourites,
    /// List the playlists, or the videos of one.
    Playlists { id: Option<i64> },
    /// List the videos played lately.
    History,
    /// Whether a playlist goes on to its next video by itself (default
    /// on; search results, favourites and the history never do). Without
    /// an argument: show the setting.
    Autoplay { state: Option<OnOff> },
}

#[derive(Subcommand)]
enum InfoCmd {
    /// List the pages and what is on them.
    List,
    /// Show a page on the TV (its number; the first without one).
    Show {
        #[arg(default_value_t = 1, value_parser = clap::value_parser!(u8).range(1..))]
        page: u8,
        /// Only this item of the page, filling the screen (its number).
        #[arg(long, value_parser = clap::value_parser!(u8).range(1..))]
        item: Option<u8>,
        /// Take the TV over even if it shows another input.
        #[arg(long)]
        force: bool,
    },
    /// Close the page on the TV.
    Hide,
    /// Save a page as a picture (PNG).
    Picture {
        file: PathBuf,
        #[arg(default_value_t = 1, value_parser = clap::value_parser!(u8).range(1..))]
        page: u8,
        #[arg(long, value_parser = clap::value_parser!(u8).range(1..))]
        item: Option<u8>,
        /// Which view of the item (its number).
        #[arg(long, requires = "item", value_parser = clap::value_parser!(u8).range(1..))]
        view: Option<u8>,
    },
    /// The settings as JSON (docs/API.md, `GET /info`), to keep or to
    /// change.
    Settings,
    /// Take the pages (and `close_after`) from a file `prmpctl info
    /// settings` wrote.
    Restore { file: PathBuf },
}

#[derive(Subcommand)]
enum WebCmd {
    /// List the saved pages.
    List,
    /// Open a saved page (its number) or an address on the TV. Without one:
    /// the page opened last.
    Open {
        page: Option<String>,
        /// Take the TV over even if it shows another input.
        #[arg(long)]
        force: bool,
    },
    /// Save a page.
    Add {
        name: String,
        url: String,
        /// How the page goes full screen: auto, video, off, key:KEY (e.g.
        /// key:f) or click:CSS-SELECTOR.
        #[arg(long, default_value = "auto")]
        fullscreen: String,
        /// Hand the page's stream to mpv instead of playing it in the
        /// browser (only where the site allows it).
        #[arg(long)]
        mpv: bool,
        /// Take the page over as soon as a video plays, instead of waiting
        /// for `prmpctl web watch` (or the app) after choosing.
        #[arg(long)]
        auto: bool,
    },
    /// Watch the video chosen on the open page: full screen, or its stream
    /// to mpv.
    Watch,
    /// Remove a saved page (its number).
    Remove { number: u64 },
    /// Full screen on (or off) for the open page.
    Fullscreen {
        #[arg(default_value = "on", value_parser = ["on", "off"])]
        on: String,
    },
    /// The open page's size: larger (in), smaller (out) or back to the
    /// default ([web] zoom); without one, show it. Remembered for the site.
    Zoom {
        #[arg(default_value = "get", value_parser = ["in", "out", "reset", "get"])]
        step: String,
    },
}

#[derive(Subcommand)]
enum RadioCmd {
    /// Search the directory (needs [downloads] enabled = true).
    Search {
        /// Part of the station's name.
        #[arg(required = true, num_args = 1..)]
        query: Vec<String>,
        /// Only stations of this country (two-letter code, e.g. DE).
        #[arg(long)]
        country: Option<String>,
        /// Only stations with this genre tag (e.g. jazz).
        #[arg(long)]
        tag: Option<String>,
        #[arg(long, default_value_t = 20)]
        limit: u32,
    },
    /// Play a station: a favourite's number (see `prmpctl radio
    /// favourites`), a directory id (from `search`) or a stream address.
    /// Without one: the station played last.
    Play {
        station: Option<String>,
        /// A name for a stream address.
        #[arg(long)]
        name: Option<String>,
        /// Take the TV over even if it shows another input.
        #[arg(long)]
        force: bool,
    },
    /// Stop the radio.
    Stop,
    /// The favourites (without a command: list them).
    #[command(visible_alias = "favorites")]
    Favourites {
        #[command(subcommand)]
        cmd: Option<FavouritesCmd>,
    },
    /// The stations played lately.
    Recent,
}

#[derive(Subcommand)]
enum ArtistCmd {
    /// Download a picture of an artist (by the MusicBrainz ID in the tags,
    /// else the only MusicBrainz artist of the name), or remove it.
    Picture {
        /// The album artist's name, as in the library.
        name: String,
        /// The MusicBrainz artist (if several are called the same; see
        /// `candidates`).
        #[arg(long)]
        mbid: Option<String>,
        /// A picture from `candidates` (File:… on Wikimedia Commons).
        #[arg(long)]
        file: Option<String>,
        /// Remove the downloaded picture instead.
        #[arg(long, conflicts_with_all = ["mbid", "file"])]
        remove: bool,
    },
    /// List pictures of the artist (and of others with that name) to
    /// choose from.
    Candidates { name: String },
    /// Download pictures of all artists that have none (in their folders
    /// or downloaded) and were never looked up; shows the progress.
    #[command(name = "pictures-missing")]
    PicturesMissing {
        /// Stop a running job instead.
        #[arg(long)]
        cancel: bool,
    },
}

/// Where a downloaded picture is from.
fn print_attribution(d: &Value) {
    let opt = |k: &str| d[k].as_str().unwrap_or("?").to_string();
    match d["state"].as_str() {
        Some("image") => {
            println!("Picture of {} stored: {}", opt("name"), opt("file"));
            println!("  by {}, {} ({})", opt("author"), opt("license"), opt("page"));
        }
        Some("removed") => println!("No picture of {} (removed).", opt("name")),
        _ => println!("No picture of {}: {}", opt("name"), opt("reason")),
    }
}

#[derive(Subcommand)]
enum FavouritesCmd {
    /// List the favourites, numbered.
    List,
    /// Add a station: a directory id (from `search`, needs [downloads]) or
    /// a stream address.
    Add {
        station: String,
        /// Its name (default: the directory's, or the address).
        #[arg(long)]
        name: Option<String>,
    },
    /// Remove a favourite by its number.
    Remove { number: usize },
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

/// The channel meant by `spec` (number, name or part of it).
fn tv_channel(socket: &PathBuf, spec: &str) -> anyhow::Result<Value> {
    let r = request(socket, "GET", "/admin/api/tv/channels")?;
    control::pick_channel(r["channels"].as_array().map(Vec::as_slice).unwrap_or_default(), spec)
}

/// An information page's item in a few words.
fn info_item(i: &Value) -> String {
    let place = i["place"]["name"].as_str().unwrap_or("?");
    let km = || i["km"].as_f64().unwrap_or(0.0);
    match i["kind"].as_str().unwrap_or("") {
        "weather" => format!("weather in {place}, {} days", i["days"]),
        "football" => {
            let l: Vec<&str> =
                i["leagues"].as_array().into_iter().flatten().filter_map(|l| l["name"].as_str()).collect();
            let t: Vec<&str> = i["teams"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
            let teams = if t.is_empty() { String::new() } else { format!("; favourites: {}", t.join(", ")) };
            format!("football: {}{teams}", l.join(", "))
        }
        "fuel" => format!("fuel prices within {} km of {place}", km()),
        "traffic" => format!("motorways within {} km of {place}", km()),
        k => k.to_string(),
    }
}

/// Minimal HTTP/1.1 request over the Unix socket.
fn request(socket: &PathBuf, method: &str, path: &str) -> anyhow::Result<Value> {
    request_with(socket, method, path, &[])
}

/// The same with a body (JSON, or a file's bytes). A 2xx answer is parsed
/// as JSON (as a string if it is not JSON); any other is an error with
/// prmpd's message.
fn request_with(socket: &PathBuf, method: &str, path: &str, body: &[u8]) -> anyhow::Result<Value> {
    let body = String::from_utf8_lossy(&request_bytes(socket, method, path, body)?).into_owned();
    Ok(serde_json::from_str(&body).unwrap_or(Value::String(body)))
}

/// The same, with the answer as it came (a picture).
fn request_bytes(socket: &PathBuf, method: &str, path: &str, body: &[u8]) -> anyhow::Result<Vec<u8>> {
    let mut s = UnixStream::connect(socket).with_context(|| {
        format!("cannot connect to {} (is prmpd running? are you root or the prmp user?)", socket.display())
    })?;
    // Exports read the titles of discs not read before; yt-dlp (online
    // videos) may also take a while.
    s.set_read_timeout(Some(Duration::from_secs(120)))?;
    write!(
        s,
        "{method} {path} HTTP/1.1\r\nHost: prmpd\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    )?;
    s.write_all(body)?;
    let mut resp = Vec::new();
    s.read_to_end(&mut resp)?;
    let at = resp.windows(4).position(|w| w == b"\r\n\r\n").context("malformed response")?;
    let head = String::from_utf8_lossy(&resp[..at]);
    let body = &resp[at + 4..];
    let status: u16 = head.split_whitespace().nth(1).and_then(|c| c.parse().ok()).context("malformed status line")?;
    let body =
        if head.to_ascii_lowercase().contains("transfer-encoding: chunked") { dechunk(body) } else { body.to_vec() };
    if !(200..300).contains(&status) {
        let body = String::from_utf8_lossy(&body);
        // prmpd answers {"error": code, "message": text}.
        if let Ok(e) = serde_json::from_str::<Value>(&body)
            && let (Some(code), Some(msg)) = (e["error"].as_str(), e["message"].as_str())
        {
            bail!("{msg} ({code}, {status})");
        }
        bail!("{status}: {}", body.trim());
    }
    Ok(body)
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

fn dechunk(mut s: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    while let Some(i) = s.windows(2).position(|w| w == b"\r\n") {
        let len = std::str::from_utf8(&s[..i]).unwrap_or("");
        let len = len.split(';').next().unwrap_or("");
        let Ok(n) = usize::from_str_radix(len.trim(), 16) else { break };
        let rest = &s[i + 2..];
        if n == 0 || rest.len() < n {
            break;
        }
        out.extend_from_slice(&rest[..n]);
        s = rest[n..].strip_prefix(b"\r\n").unwrap_or(&rest[n..]);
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

/// A station in one line: name, then country, codec and bitrate, tags.
fn station_line(s: &Value) -> String {
    let mut parts = Vec::new();
    for k in ["countrycode", "codec"] {
        if let Some(v) = s[k].as_str().filter(|v| !v.is_empty()) {
            parts.push(v.to_string());
        }
    }
    if let Some(b) = s["bitrate"].as_u64().filter(|b| *b > 0) {
        parts.push(format!("{b} kbit/s"));
    }
    let tags: Vec<&str> =
        s["tags"].as_array().map(|t| t.iter().filter_map(Value::as_str).take(4).collect()).unwrap_or_default();
    if !tags.is_empty() {
        parts.push(tags.join(", "));
    }
    let name = s["name"].as_str().filter(|n| !n.is_empty()).or(s["url"].as_str()).unwrap_or("?");
    if parts.is_empty() { name.to_string() } else { format!("{name}  ({})", parts.join(" · ")) }
}

/// Unix seconds as local date and time (by the system's `date`), else as they are.
fn when(t: &Value) -> String {
    let Some(t) = t.as_i64() else { return "-".into() };
    std::process::Command::new("date")
        .args(["-d", &format!("@{t}"), "+%Y-%m-%d %H:%M"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_else(|| t.to_string())
}

/// The routines (`GET /lights/routines`), readably.
fn print_routines(a: &Value) {
    if a["clock"]["synced"] == false {
        println!("Warning: the player's clock is not synchronised; routines may run at the wrong time.");
    }
    let rooms = a["rooms"].as_array().cloned().unwrap_or_default();
    let room =
        |id: &Value| rooms.iter().find(|r| &r["id"] == id).and_then(|r| r["name"].as_str()).unwrap_or("?").to_string();
    let routines = a["routines"].as_array().cloned().unwrap_or_default();
    if routines.is_empty() {
        println!("No routines (make them in the app: Lights, menu, Routines).");
        return;
    }
    for r in routines {
        let act = &r["action"];
        let what = match act["kind"].as_str().unwrap_or("") {
            "wake_up" => format!("wake-up light, {} min", act["minutes"]),
            "sleep" => format!("go to sleep, {} min", act["minutes"]),
            "scene" => {
                let scene = rooms
                    .iter()
                    .flat_map(|g| g["scenes"].as_array().cloned().unwrap_or_default())
                    .find(|s| s["id"] == act["scene"])
                    .and_then(|s| s["name"].as_str().map(str::to_string))
                    .unwrap_or_else(|| act["scene"].to_string());
                format!("scene {scene}")
            }
            "atmosphere" => format!("atmosphere {}", act["palette"].as_str().unwrap_or("?")),
            "off" => "off".into(),
            k => k.into(),
        };
        let rooms: Vec<String> = r["rooms"].as_array().into_iter().flatten().map(room).collect();
        let days: Vec<&str> = r["days"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|d| d.as_u64())
            .filter_map(|d| ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"].get(d as usize - 1).copied())
            .collect();
        let schedule = match (r["time"].as_str(), r["date"].as_str()) {
            (Some(t), Some(d)) => format!("{d} {t}"),
            (Some(t), None) if days.len() == 7 => format!("daily {t}"),
            (Some(t), None) => format!("{} {t}", days.join(",")),
            _ => "by hand".into(),
        };
        let mut notes = Vec::new();
        if r["enabled"] == false {
            notes.push("off".to_string());
        }
        if r["only_if_off"] == true {
            notes.push("only if the lights are off".into());
        }
        if let Some(m) = r["off_after"].as_u64() {
            notes.push(format!("off after {m} min"));
        }
        println!(
            "{:>4}  {:<20} {what}; {}; {schedule}{}",
            r["id"],
            r["name"].as_str().unwrap_or("?"),
            rooms.join(", "),
            if notes.is_empty() { String::new() } else { format!(" ({})", notes.join(", ")) }
        );
        if let Some(t) = r["next"]["at"].as_i64() {
            if r["skipped"] == true {
                let after = r["after"]["at"].as_i64().map(control::fmt_time).unwrap_or_else(|| "-".into());
                println!("        next: {} skipped; then {after}", control::fmt_time(t));
            } else {
                println!("        next: {}", control::fmt_time(t));
            }
        }
        let run = &r["running"];
        if run.is_object() {
            let mut line = format!("        running ({:.0} %)", run["progress"].as_f64().unwrap_or(0.0) * 100.0);
            if run["try"] == true {
                line.push_str(", a try");
            }
            if let Some(off) = run["off_ms"].as_i64() {
                line.push_str(&format!(", off at {}", control::fmt_time(off / 1000)));
            }
            println!("{line}");
        }
    }
}

/// The guide's source and status (`GET /tv/guide/source`), readably.
/// The report of `live-tv guide dvb`.
fn print_dvb(r: &Value) {
    println!(
        "{:.1} s, {} kB in {} packets, {} sections ({} damaged); EIT of this transponder: {} now/next, {} schedule; of others: {}{}",
        r["seconds"].as_f64().unwrap_or(0.0),
        r["bytes"].as_u64().unwrap_or(0) / 1000,
        r["packets"],
        r["sections"],
        r["crc_errors"],
        r["present_following"],
        r["schedule"],
        r["other"],
        if r["complete"] == true { "; complete" } else { "" }
    );
    for s in r["services"].as_array().into_iter().flatten() {
        let range = match (s["first"].as_i64(), s["last"].as_i64()) {
            (Some(_), Some(_)) => format!(", {} to {}", when(&s["first"]), when(&s["last"])),
            _ => String::new(),
        };
        let ch = s["channel"].as_str().map(|c| format!("  → {c}")).unwrap_or_default();
        println!(
            "  {:>5} {}: {} programmes ({} with long texts){range}{ch}",
            s["service"],
            s["name"].as_str().unwrap_or("?"),
            s["events"],
            s["long_texts"]
        );
    }
    let p = &r["sample"];
    if p.is_object() {
        println!();
        println!("{}  {}", when(&p["start"]), p["title"].as_str().unwrap_or(""));
        for k in ["subtitle", "category", "year"] {
            if !p[k].is_null() {
                println!("  {}", p[k].as_str().map_or_else(|| p[k].to_string(), str::to_string));
            }
        }
        if let Some(d) = p["desc"].as_str() {
            println!("  {}", d.replace('\n', "\n  "));
        }
    } else if r["service"].is_null() {
        println!("The channel's service was not found in the signal.");
    } else {
        println!("No programmes for the channel in the signal.");
    }
}

/// What `live-tv guide search` found.
fn print_guide_hits(r: &serde_json::Value, chans: &serde_json::Value) {
    let hits = r["programmes"].as_array().map(Vec::as_slice).unwrap_or_default();
    if hits.is_empty() {
        println!("Nothing found.");
    }
    let chans = chans["channels"].as_array().map(Vec::as_slice).unwrap_or_default();
    let mut in_text = false;
    for p in hits {
        if p["in_text"] == true && !in_text {
            in_text = true;
            println!("In the description:");
        }
        let channel = chans.iter().find(|c| c["id"] == p["channel"]).and_then(|c| c["name"].as_str()).unwrap_or("?");
        let subtitle = p["subtitle"].as_str().map(|s| format!(" – {s}")).unwrap_or_default();
        println!(
            "{}  {channel}: {}{subtitle}",
            control::fmt_time(p["start"].as_i64().unwrap_or(0)),
            p["title"].as_str().unwrap_or("")
        );
    }
}

fn print_guide(r: &Value) {
    match r["url"].as_str() {
        Some(u) => println!("Address: {u}"),
        None => println!("Address: none (set one with: prmpctl live-tv guide set URL)"),
    }
    let auto = match (r["auto"] == true, r["url"].is_string()) {
        (true, true) => format!("every {} hours", r["every_hours"]),
        (true, false) => "on, but without an address".into(),
        _ => "off".into(),
    };
    println!("Automatic updates: {auto}");
    println!("Details from the ARD guide: {}", if r["ard"] == false { "off" } else { "on" });
    println!("Details from the cable signal: {}", if r["dvb"] == false { "off" } else { "on" });
    let left = match r["images_left"].as_u64() {
        Some(n) if n > 0 => format!(", {n} still to be fetched"),
        _ => String::new(),
    };
    let of = match r["small_images_channels"].as_u64() {
        Some(0) | None => "all channels".to_string(),
        Some(n) => format!("the first {n} channels"),
    };
    println!(
        "Small pictures: {}",
        if r["small_images"] == true { format!("on, for {of}{left}") } else { "off".into() }
    );
    if r["downloads"] != true {
        println!("Downloads are switched off ([downloads] enabled = false): the player fetches no guide.");
    }
    if r["fetched"].as_i64().unwrap_or(0) > 0 {
        let source = r["source"].as_str().map(|s| format!(", {s}")).unwrap_or_default();
        println!("Guide: from {}{source}", when(&r["fetched"]));
    } else {
        println!("Guide: none");
    }
    let last = &r["last"];
    if last.is_object() {
        if last["ok"] == true {
            println!(
                "Last update: {}, {} programmes for {} channels ({} channels in the guide)",
                when(&last["at"]),
                last["programmes"],
                last["channels"],
                last["guide_channels"]
            );
            if last["dvb_channels"].as_u64().unwrap_or(0) > 0 {
                println!("  Details from the cable signal for {} channels", last["dvb_channels"]);
            }
            if let Some(e) = last["dvb_error"].as_str() {
                println!("  From the cable signal: {e}");
            }
        } else {
            println!("Last update: {}, failed: {}", when(&last["at"]), last["error"].as_str().unwrap_or("?"));
        }
        // Also used if the address does not answer (0.8.34).
        if let Some(e) = last["ard_error"].as_str() {
            println!("  The ARD guide failed: {e}");
        } else if last["ard_channels"].as_u64().unwrap_or(0) > 0 {
            println!("  Details from the ARD guide for {} channels", last["ard_channels"]);
        }
    }
    let waiting = r["dvb_waiting"].as_u64().unwrap_or(0);
    if waiting > 0 && r["stage"] != "signal" {
        println!(
            "  Cable signal: {waiting} channel{} to go, once live TV is off and no recording runs",
            if waiting == 1 { "" } else { "s" }
        );
    }
    if r["stage"] == "signal" {
        println!("Updating now: reading the cable signal; the rest of the guide is there.");
    } else if r["running"] == true {
        println!("Updating now.");
    } else if r["next"].is_i64() {
        println!("Next update: {}", when(&r["next"]));
    }
}

fn ms(v: &Value) -> String {
    v.as_u64().map(|m| format!("{m} ms")).unwrap_or_else(|| "-".into())
}

/// The lights' diagnostics, readably.
fn print_diagnostics(d: &Value) {
    let s = &d["settings"];
    println!(
        "Music lights: {} ({}), lead {} ms, lights: {}",
        if s["enabled"].as_bool() == Some(true) { "on" } else { "off" },
        s["effect"].as_str().unwrap_or("?"),
        s["lead_ms"],
        s["lights"]
            .as_array()
            .map(|a| a.iter().filter_map(|v| v.as_str()).collect::<Vec<_>>().join(", "))
            .unwrap_or_default()
    );
    let m = &d["music"];
    if m.is_object() {
        let e = &m["effect"];
        let g = &m["grid"];
        println!(
            "  last {} s: {} onsets ({} strong), {} pulses on beats, {} on onsets ({} behind the lead), {} too close",
            m["seconds"],
            e["onsets"],
            e["strong_onsets"],
            e["grid_pulses"],
            e["onset_pulses"],
            e["onset_pulses_behind"],
            e["too_close"]
        );
        println!(
            "  commands: {} sent, {} dropped (late), {} dropped (budget), {} waited",
            m["sent"], m["dropped_late"], m["dropped_budget"], m["deferred"]
        );
        println!(
            "  pacing: {} dropped (light not ready), slowed {} times, widest gap {} ms",
            m["dropped_pace"], m["slowed"], m["pace_ms"]
        );
        if g.is_object() {
            println!(
                "  tempo {} BPM, confidence {} ({})",
                g["bpm"],
                g["confidence"],
                if g["used"] == true { "used" } else { "too unsure, onsets used" }
            );
        } else {
            println!("  no tempo found");
        }
    }
    let t = &d["test"];
    if t.is_object() {
        println!(
            "Test: {} ({}), lead {} ms",
            t["kind"].as_str().unwrap_or("?"),
            t["state"].as_str().unwrap_or("?"),
            t["lead_ms"]
        );
        for st in t["steps"].as_array().into_iter().flatten() {
            let rate = st["rate"].as_f64().unwrap_or(0.0);
            let mut line = format!("  {rate}/s: {} due, {} sent", st["due"], st["sent"]);
            if st["unconfirmed"].as_u64().unwrap_or(0) > 0 {
                line += " without confirmation (Zigbee2MQTT)";
            } else {
                line += &format!(
                    ", {} acknowledged (median {}, max {})",
                    st["delivered"],
                    ms(&st["latency"]["median_ms"]),
                    ms(&st["latency"]["max_ms"])
                );
            }
            if st["failed"].as_u64().unwrap_or(0) > 0 {
                line += &format!(", {} FAILED {}", st["failed"], st["errors"]);
            }
            for k in ["late", "missed"] {
                if st[k].as_u64().unwrap_or(0) > 0 {
                    line += &format!(", {} {k}", st[k]);
                }
            }
            println!("{line}");
            for r in st["readback"].as_array().into_iter().flatten() {
                let light = r["light"].as_str().unwrap_or("?");
                match (r["level"].as_u64(), r["error"].as_str()) {
                    (Some(l), _) => println!(
                        "    {light} reports {l}, last sent {} {}",
                        r["expected"],
                        if r["ok"] == true { "(ok)" } else { "(MISSED A CHANGE)" }
                    ),
                    (None, Some("not_available")) => {}
                    (None, e) => println!("    {light}: no answer ({})", e.unwrap_or("?")),
                }
            }
        }
    }
    let z = &d["zigbee"];
    if z.is_object() {
        println!(
            "Zigbee ({}, last {} s): {} frames, {} confirmed, failed {}, confirm median {} / p90 {} / max {}, stick busy {}x, disconnects {}",
            if z["connected"] == true { "connected" } else { "NOT CONNECTED" },
            z["seconds"],
            z["sent"],
            z["delivered"],
            z["failed"],
            ms(&z["latency"]["median_ms"]),
            ms(&z["latency"]["p90_ms"]),
            ms(&z["latency"]["max_ms"]),
            z["slot_waits"],
            z["disconnects"]
        );
        for dev in z["devices"].as_array().into_iter().flatten() {
            println!(
                "  {}: {} sent, {} confirmed, {} failed, median {}, link quality {}, rssi {}, heard {} s ago",
                dev["name"].as_str().unwrap_or("?"),
                dev["sent"],
                dev["delivered"],
                dev["failed"],
                ms(&dev["latency"]["median_ms"]),
                dev["lqi"],
                dev["rssi"],
                dev["heard_s_ago"]
            );
        }
        let problems = z["problems"].as_array().cloned().unwrap_or_default();
        if !problems.is_empty() {
            println!("  recent problems (newest first):");
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        for p in problems.iter().take(10) {
            let ago = now.saturating_sub(p["at"].as_u64().unwrap_or(0)) / 1000;
            println!(
                "    {ago:>5} s ago  {}: {}",
                p["target"].as_str().unwrap_or("?"),
                p["what"].as_str().unwrap_or("?")
            );
        }
    } else {
        println!("Zigbee: delivery statistics only with prmp's own coordinator.");
    }
}

/// Report an export of metadata files; `to_library`: copy them next to the
/// videos.
fn export_metadata(r: &Value, to_library: bool) -> anyhow::Result<()> {
    let folder = PathBuf::from(r["folder"].as_str().context("unexpected response")?);
    let library = PathBuf::from(r["library"].as_str().context("unexpected response")?);
    println!(
        "Metadata files in {}: {} written, {} unchanged, {} removed.",
        folder.display(),
        r["written"],
        r["unchanged"],
        r["removed"]
    );
    for f in r["failed"].as_array().into_iter().flatten() {
        println!("  failed: {}: {}", f["video"].as_str().unwrap_or("?"), f["error"].as_str().unwrap_or("?"));
    }
    let files = r["files"].as_array().cloned().unwrap_or_default();
    if !to_library {
        println!(
            "Copy them next to the videos with:
  cp -r '{}/.' '{}/'",
            folder.display(),
            library.display()
        );
        println!("(or run this command again with --to-library).");
    } else {
        let (mut copied, mut failed) = (0, 0);
        for f in &files {
            let Some(rel) = f["file"].as_str() else { continue };
            let (from, to) = (folder.join(rel), library.join(rel));
            match std::fs::copy(&from, &to) {
                Ok(_) => copied += 1,
                Err(e) => {
                    failed += 1;
                    println!("  cannot write {}: {e}", to.display());
                }
            }
        }
        println!(
            "{copied} files copied next to the videos{}.",
            if failed > 0 { format!(", {failed} failed") } else { String::new() }
        );
        if copied > 0 {
            println!("Rescan the video library to read them: prmpctl rescan video");
        }
    }
    let nfos: Vec<&str> = files.iter().filter_map(|f| f["nfo"].as_str()).collect();
    if !nfos.is_empty() {
        println!("Once the files are next to the videos, these .nfo files are no longer read and can be removed:");
        for n in nfos {
            println!("  {}", library.join(n).display());
        }
    }
    Ok(())
}

/// "1:02:03" or "4:05"; "live" for streams.
fn duration(v: &Value) -> String {
    if v["live"].as_bool() == Some(true) {
        return "live".into();
    }
    match v["duration_ms"].as_u64() {
        Some(ms) => {
            let s = ms / 1000;
            if s >= 3600 {
                format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
            } else {
                format!("{}:{:02}", s / 60, s % 60)
            }
        }
        None => "-".into(),
    }
}

/// Numbered lines: duration, title, channel and the address.
fn print_videos(list: &[Value]) {
    for (i, v) in list.iter().enumerate() {
        let channel = v["channel"].as_str().map(|c| format!("  ({c})")).unwrap_or_default();
        let kind = if v["kind"].as_str() == Some("playlist") { "  [playlist]" } else { "" };
        // A Mediathek programme's broadcast day.
        let aired = v["aired"]
            .as_i64()
            .map(|t| {
                let d = control::local(t);
                format!("  {}-{:02}-{:02}", d.year, d.month, d.day)
            })
            .unwrap_or_default();
        println!("{:>3}  {:>8}  {}{channel}{aired}{kind}", i + 1, duration(v), v["title"].as_str().unwrap_or("?"));
        println!("     {:>8}  {}", "", v["url"].as_str().unwrap_or(""));
    }
}

fn main() -> anyhow::Result<()> {
    let args = Args::parse();
    match args.cmd {
        Cmd::Status => {
            let s = request(&args.socket, "GET", "/admin/status")?;
            println!("{}", serde_json::to_string_pretty(&s)?);
        }
        Cmd::Play { force } => {
            let body = serde_json::json!({"force": force});
            let st = request_with(&args.socket, "POST", "/admin/api/player/play", body.to_string().as_bytes())
                .map_err(control::tv_in_use)?;
            println!("{}", control::now_line(&st));
        }
        Cmd::Toggle { force } => {
            let body = serde_json::json!({"force": force});
            let st = request_with(&args.socket, "POST", "/admin/api/player/toggle", body.to_string().as_bytes())
                .map_err(control::tv_in_use)?;
            println!("{}", control::now_line(&st));
        }
        Cmd::Pause | Cmd::Stop | Cmd::Next | Cmd::Previous => {
            let what = match args.cmd {
                Cmd::Pause => "pause",
                Cmd::Stop => "stop",
                Cmd::Next => "next",
                _ => "previous",
            };
            let st = request(&args.socket, "POST", &format!("/admin/api/player/{what}"))?;
            println!("{}", control::now_line(&st));
        }
        Cmd::Seek { position } => {
            let (ms, jump) = control::parse_position(&position)?;
            control::seek(&args.socket, ms, jump)?;
        }
        Cmd::Volume { cmd } => {
            let cmd = match cmd {
                VolumeArg::Up => "up",
                VolumeArg::Down => "down",
                VolumeArg::Mute => "mute",
            };
            request(&args.socket, "POST", &format!("/admin/api/volume/{cmd}"))?;
        }
        Cmd::TvPower { cmd } => {
            let cmd = match cmd {
                PowerArg::On => "on",
                PowerArg::Off => "off",
                PowerArg::Toggle => "toggle",
            };
            request(&args.socket, "POST", &format!("/admin/api/tv-power/{cmd}"))?;
        }
        Cmd::Recordings { cmd: None | Some(RecCmd::List) } => {
            control::print_recordings(&request(&args.socket, "GET", "/admin/api/recordings")?);
        }
        Cmd::Recordings { cmd: Some(RecCmd::Add { channel, title, at, until, length, name }) } => {
            control::record(&args.socket, &channel, &title, at.as_deref(), until.as_deref(), length.as_deref(), name)?;
        }
        Cmd::Recordings { cmd: Some(RecCmd::Cancel { id }) } => {
            request(&args.socket, "POST", &format!("/admin/api/recordings/{id}/stop"))?;
            println!("Recording {id} cancelled (or ended; what it got is kept).");
        }
        Cmd::Recordings { cmd: Some(RecCmd::Delete { id }) } => {
            request(&args.socket, "DELETE", &format!("/admin/api/recordings/{id}")).map_err(|e| {
                if e.to_string().contains("(recording,") {
                    anyhow::anyhow!(
                        "recording {id} is still running: end it with \"prmpctl recordings cancel {id}\" first"
                    )
                } else {
                    e
                }
            })?;
            println!("Recording {id} deleted.");
        }
        Cmd::Recordings { cmd: Some(RecCmd::Play { id, from_start, force }) } => {
            let body = serde_json::json!({"resume": !from_start, "force": force});
            let st = request_with(
                &args.socket,
                "POST",
                &format!("/admin/api/recordings/{id}/play"),
                body.to_string().as_bytes(),
            )
            .map_err(control::tv_in_use)?;
            println!("{}", control::now_line(&st));
        }
        Cmd::Video(VideoCmd::List { words }) => {
            control::print_video_list(&control::videos(&args.socket)?, &words);
        }
        Cmd::Video(VideoCmd::Play { id, from_start, title, force }) => {
            let body = serde_json::json!({"resume": !from_start, "title": title, "force": force});
            let st = request_with(
                &args.socket,
                "POST",
                &format!("/admin/api/videos/{id}/play"),
                body.to_string().as_bytes(),
            )
            .map_err(control::tv_in_use)?;
            println!("{}", control::now_line(&st));
        }
        Cmd::LiveTv(TvCmd::Play { channel, force }) => control::watch(&args.socket, &channel, force)?,
        Cmd::LiveTv(TvCmd::Previous { force }) => control::watch_previous(&args.socket, force)?,
        Cmd::LiveTv(TvCmd::Programmes { channel, hours }) => control::print_programmes(&args.socket, &channel, hours)?,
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
            println!("Device {id} removed.");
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
        Cmd::Lights(LightsCmd::Diag { reset, watch }) => {
            if reset {
                request(&args.socket, "POST", "/admin/api/lights/diagnostics/reset")?;
            }
            loop {
                let d = request(&args.socket, "GET", "/admin/api/lights/diagnostics")?;
                print_diagnostics(&d);
                if !watch {
                    break;
                }
                std::thread::sleep(Duration::from_secs(2));
                println!();
            }
        }
        Cmd::Lights(LightsCmd::Atmosphere { cmd }) => {
            let a = request(&args.socket, "GET", "/admin/api/lights/atmospheres")?;
            let list = |k: &str| a[k].as_array().cloned().unwrap_or_default();
            let find = |k: &str, key: &str, what: &str| -> anyhow::Result<Value> {
                let l = list(k);
                l.iter()
                    .find(|x| x["id"].to_string().trim_matches('"') == key)
                    .or_else(|| l.iter().find(|x| x["name"].as_str().is_some_and(|n| n.eq_ignore_ascii_case(key))))
                    .cloned()
                    .with_context(|| format!("no {what} \"{key}\""))
            };
            match cmd.unwrap_or(AtmosphereCmd::List) {
                AtmosphereCmd::List => {
                    println!("Palettes:");
                    for p in list("palettes") {
                        let colours: Vec<&str> =
                            p["colors"].as_array().into_iter().flatten().filter_map(|c| c.as_str()).collect();
                        println!(
                            "  {:<12} {:<16} {} (speed {}, brightness {}, depth {})",
                            p["id"].as_str().unwrap_or("?"),
                            p["name"].as_str().unwrap_or("?"),
                            colours.join(" "),
                            p["speed"],
                            p["brightness"],
                            p["depth"]
                        );
                    }
                    println!("Rooms:");
                    for r in list("rooms") {
                        let at = &r["atmosphere"];
                        let what = match at["palette"].as_str() {
                            Some(p) => format!(
                                "{p} (speed {}, brightness {}, depth {})",
                                at["speed"], at["brightness"], at["depth"]
                            ),
                            None => "-".into(),
                        };
                        let shortcuts: Vec<&str> =
                            r["shortcuts"].as_array().into_iter().flatten().filter_map(|c| c.as_str()).collect();
                        let shortcuts = if shortcuts.is_empty() {
                            String::new()
                        } else {
                            format!("  [shortcuts: {}]", shortcuts.join(", "))
                        };
                        println!("  {:>4}  {:<20} {what}{shortcuts}", r["id"], r["name"].as_str().unwrap_or("?"));
                    }
                }
                AtmosphereCmd::Start { room, palette, speed, brightness, depth } => {
                    let r = find("rooms", &room, "room")?;
                    let p = find("palettes", &palette, "palette")?;
                    let mut body = serde_json::json!({"palette": p["id"]});
                    if let Some(s) = speed {
                        body["speed"] = s.into();
                    }
                    if let Some(b) = brightness {
                        body["brightness"] = b.into();
                    }
                    if let Some(d) = depth {
                        body["depth"] = d.into();
                    }
                    let path = format!("/admin/api/lights/groups/{}/atmosphere", r["id"]);
                    request_with(&args.socket, "POST", &path, body.to_string().as_bytes())?;
                    println!(
                        "Atmosphere {} running in {}.",
                        p["name"].as_str().unwrap_or("?"),
                        r["name"].as_str().unwrap_or("?")
                    );
                }
                AtmosphereCmd::Stop { room } => {
                    let r = find("rooms", &room, "room")?;
                    request(&args.socket, "DELETE", &format!("/admin/api/lights/groups/{}/atmosphere", r["id"]))?;
                    println!("Atmosphere in {} stopped.", r["name"].as_str().unwrap_or("?"));
                }
                AtmosphereCmd::Restore => {
                    request(&args.socket, "POST", "/admin/api/lights/palettes/restore")?;
                    println!("Built-in palettes restored.");
                }
            }
        }
        Cmd::Lights(LightsCmd::Routines { cmd }) => {
            let a = request(&args.socket, "GET", "/admin/api/lights/routines")?;
            let routines = a["routines"].as_array().cloned().unwrap_or_default();
            let find = |key: &str| -> anyhow::Result<Value> {
                routines
                    .iter()
                    .find(|x| x["id"].as_u64().is_some_and(|i| i.to_string() == key))
                    .or_else(|| {
                        routines.iter().find(|x| x["name"].as_str().is_some_and(|n| n.eq_ignore_ascii_case(key)))
                    })
                    .cloned()
                    .with_context(|| format!("no routine \"{key}\""))
            };
            let name = |r: &Value| r["name"].as_str().unwrap_or("?").to_string();
            match cmd.unwrap_or(RoutineCmd::List) {
                RoutineCmd::List => print_routines(&a),
                RoutineCmd::Start { routine } => {
                    let r = find(&routine)?;
                    request_with(
                        &args.socket,
                        "POST",
                        &format!("/admin/api/lights/routines/{}/start", r["id"]),
                        b"{}",
                    )?;
                    println!("Routine {} started.", name(&r));
                }
                RoutineCmd::Try { routine } => {
                    let r = find(&routine)?;
                    request_with(
                        &args.socket,
                        "POST",
                        &format!("/admin/api/lights/routines/{}/start", r["id"]),
                        br#"{"try":true}"#,
                    )?;
                    println!("Trying routine {}: the lights are put back after it.", name(&r));
                }
                RoutineCmd::Stop { routine } => {
                    let r = find(&routine)?;
                    request(&args.socket, "POST", &format!("/admin/api/lights/routines/{}/stop", r["id"]))?;
                    println!("Routine {} stopped.", name(&r));
                }
                RoutineCmd::Skip { routine, undo } => {
                    let r = find(&routine)?;
                    let body = serde_json::json!({"skip": !undo}).to_string();
                    request_with(
                        &args.socket,
                        "POST",
                        &format!("/admin/api/lights/routines/{}/skip", r["id"]),
                        body.as_bytes(),
                    )?;
                    if undo {
                        println!("Routine {} runs next time after all.", name(&r));
                    } else {
                        println!("Routine {}: the next run is skipped.", name(&r));
                    }
                }
            }
        }
        Cmd::Lights(LightsCmd::Test { kind }) => {
            let k = match kind {
                TestArg::Sync => "sync",
                TestArg::Rate => "rate",
                TestArg::Stop => "stop",
            };
            let body = serde_json::json!({"kind": k}).to_string();
            request_with(&args.socket, "POST", "/admin/api/lights/test", body.as_bytes())?;
            if kind == TestArg::Stop {
                println!("Test stopped.");
                return Ok(());
            }
            println!("Test running (prmpctl lights test stop to end it)…");
            let mut last = String::new();
            loop {
                std::thread::sleep(Duration::from_millis(500));
                let d = request(&args.socket, "GET", "/admin/api/lights/diagnostics")?;
                let t = &d["test"];
                let state = t["state"].as_str().unwrap_or("?");
                let line = format!("  {}/{} changes, lead {} ms", t["done"], t["changes"], t["lead_ms"]);
                if line != last {
                    println!("{line}");
                    last = line;
                }
                if state != "running" {
                    println!("Test {state}.");
                    print_diagnostics(&d);
                    break;
                }
            }
        }
        Cmd::Video(VideoCmd::ExportMetadata { id, to_library }) => {
            let body = serde_json::json!({ "id": id }).to_string();
            let r = request_with(&args.socket, "POST", "/admin/api/videos/export_metadata", body.as_bytes())?;
            export_metadata(&r, to_library)?;
        }
        Cmd::Video(VideoCmd::Lookup { id, imdb, lang }) => {
            let body = serde_json::json!({ "imdb": imdb, "lang": lang }).to_string();
            let r = request_with(&args.socket, "POST", &format!("/admin/api/videos/{id}/lookup"), body.as_bytes())?;
            let d = &r["details"];
            let name = d["label"].as_str().or(d["imdb"].as_str()).unwrap_or("?");
            let eps = d["episodes"].as_array().map_or(0, Vec::len);
            println!(
                "Details of {name} stored{}{}.",
                if r["poster"] == true { ", with a poster" } else { "" },
                if eps > 0 { format!(", {eps} episodes") } else { String::new() }
            );
        }
        Cmd::Video(VideoCmd::LookupMissing { lang, cancel }) => {
            if cancel {
                request(&args.socket, "DELETE", "/admin/api/videos/lookup_missing")?;
                println!("Stopping after the current video.");
                return Ok(());
            }
            let body = serde_json::json!({ "lang": lang }).to_string();
            let mut st = request_with(&args.socket, "POST", "/admin/api/videos/lookup_missing", body.as_bytes())?;
            println!("Looking up details (prmpctl video lookup-missing --cancel stops it)…");
            let mut last = String::new();
            loop {
                let line =
                    format!("  {} of {} ({} found, {} failed)", st["done"], st["total"], st["found"], st["failed"]);
                if line != last {
                    println!("{line}");
                    last = line;
                }
                if st["running"] != true {
                    break;
                }
                std::thread::sleep(Duration::from_secs(1));
                st = request(&args.socket, "GET", "/admin/api/videos/lookup_missing")?;
            }
            for f in st["failures"].as_array().into_iter().flatten() {
                println!(
                    "  {} ({}): {}",
                    f["title"].as_str().unwrap_or("?"),
                    f["id"],
                    f["error"].as_str().unwrap_or("?")
                );
            }
            match st["error"].as_str() {
                Some(e) => println!("Stopped: {e}"),
                None if st["cancelled"] == true => println!("Cancelled."),
                None => println!("Done."),
            }
        }
        Cmd::Artist(ArtistCmd::Picture { name, mbid, file, remove }) => {
            if remove {
                let r = request(
                    &args.socket,
                    "DELETE",
                    &format!("/admin/api/library/artists/image?name={}", percent_encode(&name)),
                )?;
                println!("{}", if r["removed"] == true { "Removed." } else { "There was no downloaded picture." });
                return Ok(());
            }
            let body = serde_json::json!({ "name": name, "mbid": mbid, "file": file }).to_string();
            let r = request_with(&args.socket, "POST", "/admin/api/library/artists/image/lookup", body.as_bytes())?;
            print_attribution(&r["download"]);
        }
        Cmd::Artist(ArtistCmd::Candidates { name }) => {
            let path = format!("/admin/api/library/artists/image/candidates?name={}", percent_encode(&name));
            let r = request(&args.socket, "GET", &path)?;
            let list = r["candidates"].as_array().cloned().unwrap_or_default();
            if list.is_empty() {
                println!("Nothing found.");
            }
            for c in list {
                let s = |k: &str| c[k].as_str().unwrap_or("").to_string();
                let dis =
                    if s("disambiguation").is_empty() { String::new() } else { format!(" ({})", s("disambiguation")) };
                println!("{}{dis}  --mbid {}", s("artist"), s("mbid"));
                println!("  --file \"{}\"  {}, {}", s("file"), s("author"), s("license"));
            }
        }
        Cmd::Artist(ArtistCmd::PicturesMissing { cancel }) => {
            let path = "/admin/api/library/artists/images_missing";
            if cancel {
                request(&args.socket, "DELETE", path)?;
                println!("Stopping after the current artist.");
                return Ok(());
            }
            let mut st = request(&args.socket, "POST", path)?;
            println!("Looking up pictures (prmpctl artist pictures-missing --cancel stops it)…");
            let mut last = String::new();
            loop {
                let line = format!(
                    "  {} of {} ({} found, {} without a picture, {} failed)",
                    st["done"], st["total"], st["found"], st["not_found"], st["failed"]
                );
                if line != last {
                    println!("{line}");
                    last = line;
                }
                if st["running"] != true {
                    break;
                }
                std::thread::sleep(Duration::from_secs(1));
                st = request(&args.socket, "GET", path)?;
            }
            for f in st["failures"].as_array().into_iter().flatten() {
                println!("  {}: {}", f["name"].as_str().unwrap_or("?"), f["error"].as_str().unwrap_or("?"));
            }
            match st["error"].as_str() {
                Some(e) => println!("Stopped: {e}"),
                None if st["cancelled"] == true => println!("Cancelled."),
                None => println!("Done."),
            }
        }
        Cmd::Video(VideoCmd::Search { title, lang }) => {
            let path =
                format!("/admin/api/videos/lookup/search?q={}&lang={}", percent_encode(&title), percent_encode(&lang));
            let r = request(&args.socket, "GET", &path)?;
            let hits = r["hits"].as_array().cloned().unwrap_or_default();
            if hits.is_empty() {
                println!("Nothing found.");
            }
            for h in hits {
                let year = h["year"].as_i64().map(|y| format!(" ({y})")).unwrap_or_default();
                println!(
                    "{}  {}{year}  {}",
                    h["imdb"].as_str().unwrap_or("?"),
                    h["label"].as_str().unwrap_or("?"),
                    h["description"].as_str().unwrap_or("")
                );
            }
        }
        Cmd::Video(VideoCmd::Picture { state }) => {
            if let Some(st) = state {
                let body = serde_json::json!({ "picture": matches!(st, OnOff::On) }).to_string();
                request_with(&args.socket, "POST", "/admin/api/video/select", body.as_bytes())?;
            }
            let st = request(&args.socket, "GET", "/admin/status")?;
            match st["video"]["picture"].as_bool() {
                Some(true) => println!("Picture on."),
                Some(false) => println!("Picture off (sound only)."),
                None if st["video"].is_object() => bail!("this player cannot switch the picture off"),
                None => println!("No video is playing."),
            }
        }
        Cmd::Video(VideoCmd::Subtitles { mode }) => {
            if let Some(m) = mode {
                let m = match m {
                    SubtitleMode::Off => "off",
                    SubtitleMode::Forced => "forced",
                    SubtitleMode::On => "on",
                };
                let body = serde_json::json!({ "subtitles": m }).to_string();
                request_with(&args.socket, "PUT", "/admin/api/player/options", body.as_bytes())?;
            }
            let st = request(&args.socket, "GET", "/admin/status")?;
            match st["subtitles"].as_str() {
                Some("off") => println!("Subtitles: off."),
                Some("on") => println!("Subtitles: on, in the preferred languages."),
                Some(_) => println!("Subtitles: only forced (parts in another language)."),
                None => bail!("this player has no subtitle setting"),
            }
        }
        Cmd::Video(VideoCmd::Mode { mode }) => {
            if let Some(m) = mode {
                let body = serde_json::json!({ "video_mode": m }).to_string();
                request_with(&args.socket, "PUT", "/admin/api/player/options", body.as_bytes())?;
            }
            let r = request(&args.socket, "GET", "/admin/api/video/modes")?;
            match r["setting"].as_str() {
                Some("auto") => println!("Display mode: auto (follows each video)."),
                Some(m) => println!("Display mode: {m} (fixed)."),
                None => bail!("this player has no display mode setting"),
            }
            match r["modes"].as_array().filter(|m| !m.is_empty()) {
                Some(modes) => {
                    println!("Modes of {}:", r["connector"].as_str().unwrap_or("the TV"));
                    for m in modes {
                        let preferred = if m["preferred"].as_bool() == Some(true) { "  (preferred)" } else { "" };
                        println!("  {}{preferred}", m["name"].as_str().unwrap_or("?"));
                    }
                }
                None => println!("No TV connected (or its modes cannot be read)."),
            }
        }
        Cmd::Video(VideoCmd::Bars { when }) => {
            if let Some(w) = when {
                let w = match w {
                    BlackBars::Never => "never",
                    BlackBars::Always => "always",
                    BlackBars::Dvd => "dvd",
                };
                let body = serde_json::json!({ "black_bars": w }).to_string();
                request_with(&args.socket, "PUT", "/admin/api/player/options", body.as_bytes())?;
            }
            let st = request(&args.socket, "GET", "/admin/status")?;
            match st["black_bars"].as_str() {
                Some("never") => println!("Black bars: kept."),
                Some("always") => println!("Black bars: removed (videos decoded in software)."),
                Some(_) => println!("Black bars: removed on DVDs."),
                None => bail!("this player has no black bar setting"),
            }
        }
        Cmd::Video(VideoCmd::View { setting, value }) => {
            let name = match setting {
                ViewSetting::Deinterlace => "deinterlace",
                ViewSetting::Aspect => "aspect",
                ViewSetting::Zoom => "zoom",
                ViewSetting::Quality => "quality",
            };
            // Deinterlacing is off/auto/on as in the app; the player (as
            // mpv) says no/auto/yes.
            let value = match (name, value.as_str()) {
                ("deinterlace", "off") => "no".to_string(),
                ("deinterlace", "on") => "yes".to_string(),
                _ => value,
            };
            let body = serde_json::json!({ name: value }).to_string();
            request_with(&args.socket, "POST", "/admin/api/video/select", body.as_bytes())?;
            let st = request(&args.socket, "GET", "/admin/status")?;
            if let Some(v) = st["video"]["view"][name].as_str() {
                let v = match (name, v) {
                    ("deinterlace", "no") => "off",
                    ("deinterlace", "yes") => "on",
                    _ => v,
                };
                println!("{name}: {v}");
            }
        }
        Cmd::LiveTv(TvCmd::Import { file, add }) => {
            let mode = if add { "add" } else { "replace" };
            let address = file.to_str().filter(|f| f.starts_with("http://") || f.starts_with("https://"));
            let r = match address {
                Some(url) => request_with(
                    &args.socket,
                    "POST",
                    &format!("/admin/api/tv/channels/import?mode={mode}&url={}", percent_encode(url)),
                    &[],
                )?,
                None => {
                    let data = std::fs::read(&file).with_context(|| format!("cannot read {}", file.display()))?;
                    request_with(&args.socket, "POST", &format!("/admin/api/tv/channels/import?mode={mode}"), &data)?
                }
            };
            if add {
                println!(
                    "{} channels in the playlist: {} added, {} in the list already, {} entries skipped.",
                    r["channels"], r["added"], r["kept"], r["skipped"]
                );
            } else {
                println!(
                    "Imported {} channels ({} known before, {} removed, {} entries skipped).",
                    r["channels"], r["kept"], r["removed"], r["skipped"]
                );
            }
        }
        Cmd::LiveTv(TvCmd::Add { name, url, at, group, guide_id, logo }) => {
            let mut body =
                serde_json::json!({"name": name, "url": url, "group": group, "epg_id": guide_id, "logo": logo});
            if let Some(at) = at {
                body["index"] = at.saturating_sub(1).into();
            }
            let r = request_with(&args.socket, "POST", "/admin/api/tv/channels", body.to_string().as_bytes())?;
            println!("Added {} as channel {}.", r["channel"]["name"].as_str().unwrap_or("?"), r["channel"]["number"]);
        }
        Cmd::LiveTv(TvCmd::Edit { channel, name, url, group, guide_id, logo }) => {
            let c = tv_channel(&args.socket, &channel)?;
            let mut body = serde_json::json!({});
            for (k, v) in [("name", name), ("url", url), ("group", group), ("epg_id", guide_id), ("logo", logo)] {
                if let Some(v) = v {
                    body[k] = v.into();
                }
            }
            anyhow::ensure!(
                body.as_object().is_some_and(|o| !o.is_empty()),
                "nothing to change (see prmpctl help live-tv edit)"
            );
            request_with(
                &args.socket,
                "PUT",
                &format!("/admin/api/tv/channels/{}", c["id"]),
                body.to_string().as_bytes(),
            )?;
            println!("Changed {}.", c["name"].as_str().unwrap_or("?"));
        }
        Cmd::LiveTv(TvCmd::Move { channel, place }) => {
            anyhow::ensure!(place >= 1, "places start at 1");
            let c = tv_channel(&args.socket, &channel)?;
            let body = serde_json::json!({"to": place - 1});
            request_with(
                &args.socket,
                "POST",
                &format!("/admin/api/tv/channels/{}/move", c["id"]),
                body.to_string().as_bytes(),
            )?;
            println!("Moved {} to place {place}.", c["name"].as_str().unwrap_or("?"));
        }
        Cmd::LiveTv(TvCmd::Remove { channel }) => {
            let c = tv_channel(&args.socket, &channel)?;
            request(&args.socket, "DELETE", &format!("/admin/api/tv/channels/{}", c["id"]))?;
            println!("Removed {}.", c["name"].as_str().unwrap_or("?"));
        }
        Cmd::LiveTv(cmd @ (TvCmd::Hide { .. } | TvCmd::Show { .. })) => {
            let (TvCmd::Hide { channel } | TvCmd::Show { channel }) = &cmd else { unreachable!() };
            let hide = matches!(cmd, TvCmd::Hide { .. });
            let c = tv_channel(&args.socket, channel)?;
            let body = serde_json::json!({"hidden": hide});
            request_with(
                &args.socket,
                "PUT",
                &format!("/admin/api/tv/channels/{}", c["id"]),
                body.to_string().as_bytes(),
            )?;
            println!("{} {}.", if hide { "Hid" } else { "Showing" }, c["name"].as_str().unwrap_or("?"));
        }
        Cmd::LiveTv(TvCmd::Screen { key, illustrated }) => {
            let name =
                clap::ValueEnum::to_possible_value(&key).map(|v| v.get_name().replace('-', "_")).unwrap_or_default();
            let view = if illustrated { "illustrated" } else { "list" };
            let body = serde_json::json!({"key": name, "view": view});
            let r = request_with(&args.socket, "POST", "/admin/api/tv/screen-guide", body.to_string().as_bytes())?;
            let open = r["open"].as_bool().unwrap_or(false);
            println!("{}", if open { "The guide is on the TV." } else { "The guide is closed." });
        }
        Cmd::LiveTv(TvCmd::Teletext { page, channel, sub, show, mix, hide }) => {
            if hide {
                request(&args.socket, "POST", "/admin/api/tv/teletext/hide")?;
                println!("Teletext is closed.");
                return Ok(());
            }
            if show {
                let mode = if mix { "mix" } else { "page" };
                let body = serde_json::json!({"page": page, "sub": sub, "mode": mode});
                let r = request_with(&args.socket, "POST", "/admin/api/tv/teletext/show", body.to_string().as_bytes())?;
                println!("Teletext page {} is on the TV.", r["shown"]["page"]);
                return Ok(());
            }
            let id = match channel {
                Some(c) => Some(tv_channel(&args.socket, &c)?["id"].clone()),
                None => None,
            };
            let q = |extra: &str| match &id {
                Some(id) => format!("?channel={id}{extra}"),
                None => extra.replacen('&', "?", 1),
            };
            let info = request(&args.socket, "GET", &format!("/admin/api/tv/teletext{}", q("")))?;
            let number = page.or(info["initial_page"].as_u64().map(|n| n as u16)).unwrap_or(100);
            let extra = sub.map(|s| format!("&sub={s}")).unwrap_or_default();
            let r = request(&args.socket, "GET", &format!("/admin/api/tv/teletext/page/{number}{}", q(&extra)))?;
            for row in r["rows"].as_array().cloned().unwrap_or_default() {
                println!("{}", teletext_plain(row["text"].as_str().unwrap_or("")));
            }
            let source = match info["site"].as_str() {
                Some(site) if info["source"] == "web" => format!("{site} on the web"),
                _ => "the stream".to_string(),
            };
            let pages = info["pages"].as_array().map_or(0, |p| p.len());
            println!();
            println!(
                "{}, from {source}: {} ({pages} pages so far)",
                info["name"].as_str().unwrap_or("?"),
                r["state"].as_str().unwrap_or("?")
            );
            if let Some(m) = r["message"].as_str() {
                println!("{m}");
            }
            if r["found"] != true {
                match r["next"].as_u64() {
                    Some(n) => println!("There is no page {number}; the next is {n}."),
                    None => println!("Page {number} has not come yet; try again in a moment."),
                }
            } else if let Some(subs) = r["subpages"].as_array().filter(|s| !s.is_empty()) {
                println!("Subpage {} of {}.", r["sub"], subs.len());
            }
        }
        Cmd::LiveTv(TvCmd::List) => {
            let r = request(&args.socket, "GET", "/admin/api/tv/channels")?;
            let list = r["channels"].as_array().cloned().unwrap_or_default();
            if list.is_empty() {
                println!("No channels; import a playlist with: prmpctl live-tv import FILE");
            }
            for (place, c) in list.iter().enumerate() {
                let number = match c["number"].as_u64() {
                    Some(0) | None => "  -".to_string(),
                    Some(n) => format!("{n:>3}"),
                };
                let hidden = if c["hidden"].as_bool() == Some(true) { "  (hidden)" } else { "" };
                let guide = c["epg_id"].as_str().map(|g| format!("  [guide: {g}]")).unwrap_or_default();
                println!(
                    "{:>3}. {number}  {}{hidden}{guide}  {}",
                    place + 1,
                    c["name"].as_str().unwrap_or("?"),
                    c["url"].as_str().unwrap_or("")
                );
            }
        }
        Cmd::LiveTv(TvCmd::Guide { cmd }) => match cmd.unwrap_or(GuideCmd::Show) {
            GuideCmd::Show => print_guide(&request(&args.socket, "GET", "/admin/api/tv/guide/source")?),
            GuideCmd::Set { url, auto, every, ard, dvb, small_images, small_images_channels } => {
                let mut body = serde_json::json!({});
                if let Some(u) = url {
                    body["url"] = u.into();
                }
                if let Some(a) = auto {
                    body["auto"] = matches!(a, OnOff::On).into();
                }
                if let Some(h) = every {
                    body["every_hours"] = h.into();
                }
                if let Some(a) = ard {
                    body["ard"] = matches!(a, OnOff::On).into();
                }
                if let Some(d) = dvb {
                    body["dvb"] = matches!(d, OnOff::On).into();
                }
                if let Some(i) = small_images {
                    body["small_images"] = matches!(i, OnOff::On).into();
                }
                if let Some(n) = small_images_channels {
                    body["small_images_channels"] = n.into();
                }
                let r = request_with(&args.socket, "PUT", "/admin/api/tv/guide/source", body.to_string().as_bytes())?;
                print_guide(&r);
            }
            GuideCmd::Dvb { channel } => {
                let c = tv_channel(&args.socket, &channel)?;
                println!("Reading the guide in the signal of {} (up to 75 s)…", c["name"].as_str().unwrap_or("?"));
                let r = request(&args.socket, "GET", &format!("/admin/api/tv/guide/dvb?channel={}", c["id"]))?;
                print_dvb(&r);
            }
            GuideCmd::Search { words, limit } => {
                let q = percent_encode(&words.join(" "));
                let r = request(&args.socket, "GET", &format!("/admin/api/tv/guide/search?q={q}&limit={limit}"))?;
                let chans = request(&args.socket, "GET", "/admin/api/tv/channels")?;
                print_guide_hits(&r, &chans);
            }
            GuideCmd::Channels { words } => {
                let r = request(&args.socket, "GET", "/admin/api/tv/guide/channels")?;
                let chans = request(&args.socket, "GET", "/admin/api/tv/channels")?;
                let chans = chans["channels"].as_array().cloned().unwrap_or_default();
                let list = r["channels"].as_array().cloned().unwrap_or_default();
                if list.is_empty() {
                    println!("No guide channels known yet (prmpctl live-tv guide update).");
                }
                let low = words.join(" ").to_lowercase();
                for g in list {
                    let id = g["id"].as_str().unwrap_or("");
                    let names: Vec<&str> =
                        g["names"].as_array().into_iter().flatten().filter_map(|n| n.as_str()).collect();
                    if !low.is_empty()
                        && !id.to_lowercase().contains(&low)
                        && !names.iter().any(|n| n.to_lowercase().contains(&low))
                    {
                        continue;
                    }
                    let paired: Vec<&str> = g["paired"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|p| chans.iter().find(|c| c["id"] == *p))
                        .filter_map(|c| c["name"].as_str())
                        .collect();
                    let paired = if paired.is_empty() { String::new() } else { format!("  → {}", paired.join(", ")) };
                    println!("{id}  {}{paired}", names.join(" / "));
                }
            }
            GuideCmd::Update => {
                request(&args.socket, "POST", "/admin/api/tv/guide/update")?;
                println!("Fetching the guide…");
                // No time limit: reading the cable signal takes up to
                // MAX_TUNE per transponder. prmpd always ends an update.
                let start = Instant::now();
                let mut minutes = 0;
                let mut signal = false;
                loop {
                    std::thread::sleep(Duration::from_secs(1));
                    let r = request(&args.socket, "GET", "/admin/api/tv/guide/source")?;
                    if r["running"] != true {
                        print_guide(&r);
                        if r["last"]["ok"] != true {
                            bail!("the guide could not be updated");
                        }
                        break;
                    }
                    if !signal && r["stage"] == "signal" {
                        signal = true;
                        println!("The guide is there. Reading details from the cable signal (some minutes)…");
                    }
                    if start.elapsed().as_secs() / 60 > minutes {
                        minutes += 1;
                        println!("…still running after {minutes} min (Ctrl-C ends only this wait, not the update)");
                    }
                }
            }
        },
        Cmd::Online(OnlineCmd::Search { query, limit, playlists, mediathek }) => {
            let q = percent_encode(&query.join(" "));
            let limit = limit.map(|n| format!("&limit={n}")).unwrap_or_default();
            let kind = if playlists { "playlist" } else { "video" };
            let source = if mediathek { "mediathek" } else { "youtube" };
            let r = request(
                &args.socket,
                "GET",
                &format!("/admin/api/online/search?q={q}{limit}&kind={kind}&source={source}"),
            )?;
            let list = r["results"].as_array().cloned().unwrap_or_default();
            if list.is_empty() {
                println!("Nothing found.");
            }
            print_videos(&list);
        }
        Cmd::Online(OnlineCmd::Play { url, playlist, entry, from_start, force }) => {
            let mut body = serde_json::json!({"resume": !from_start, "force": force});
            match (url, playlist) {
                (_, Some(id)) => {
                    body["playlist"] = id.into();
                    body["index"] = entry.saturating_sub(1).into();
                }
                (Some(url), None) => body["url"] = url.into(),
                (None, None) => bail!("give an address or --playlist"),
            }
            let st = request_with(&args.socket, "POST", "/admin/api/online/play", body.to_string().as_bytes())?;
            let v = &st["video"];
            let o = &v["online"];
            match o["count"].as_u64() {
                Some(n) if n > 1 => {
                    println!(
                        "Playing \"{}\" ({} of {n}).",
                        v["title"].as_str().unwrap_or("?"),
                        o["index"].as_u64().unwrap_or(0) + 1
                    )
                }
                _ => println!("Playing \"{}\".", v["title"].as_str().unwrap_or("?")),
            }
        }
        Cmd::Online(OnlineCmd::Save { url, name }) => {
            let body = serde_json::json!({"source": url, "name": name});
            let p = request_with(&args.socket, "POST", "/admin/api/online/playlists", body.to_string().as_bytes())?;
            println!(
                "Saved as playlist {} \"{}\" ({} videos).",
                p["id"],
                p["name"].as_str().unwrap_or("?"),
                p["length"]
            );
        }
        Cmd::Online(OnlineCmd::Update { id }) => {
            let p = request_with(&args.socket, "POST", &format!("/admin/api/online/playlists/{id}/update"), b"")?;
            println!("Updated \"{}\" ({} videos).", p["name"].as_str().unwrap_or("?"), p["length"]);
        }
        Cmd::Online(OnlineCmd::Favourites) => {
            let r = request(&args.socket, "GET", "/admin/api/online/favorites")?;
            let list = r["favorites"].as_array().cloned().unwrap_or_default();
            if list.is_empty() {
                println!("No favourites.");
            }
            print_videos(&list);
        }
        Cmd::Online(OnlineCmd::Playlists { id: None }) => {
            let r = request(&args.socket, "GET", "/admin/api/online/playlists")?;
            let list = r["playlists"].as_array().cloned().unwrap_or_default();
            if list.is_empty() {
                println!("No playlists.");
            }
            for p in list {
                let source = p["source"].as_str().map(|s| format!("  <{s}>")).unwrap_or_default();
                println!("{:>4}  {:>4} videos  {}{source}", p["id"], p["length"], p["name"].as_str().unwrap_or("?"));
            }
        }
        Cmd::Online(OnlineCmd::Playlists { id: Some(id) }) => {
            let r = request(&args.socket, "GET", &format!("/admin/api/online/playlists/{id}"))?;
            println!("{}", r["playlist"]["name"].as_str().unwrap_or("?"));
            print_videos(&r["entries"].as_array().cloned().unwrap_or_default());
        }
        Cmd::Online(OnlineCmd::Autoplay { state }) => {
            if let Some(s) = state {
                let body = serde_json::json!({ "online_autoplay": matches!(s, OnOff::On) }).to_string();
                request_with(&args.socket, "PUT", "/admin/api/player/options", body.as_bytes())?;
            }
            let st = request(&args.socket, "GET", "/admin/status")?;
            match st["online_autoplay"].as_bool() {
                Some(true) => println!("Autoplay: on (a playlist plays one video after the other)."),
                Some(false) => println!("Autoplay: off (each video plays by itself)."),
                None => bail!("this player has no autoplay setting"),
            }
        }
        Cmd::Online(OnlineCmd::History) => {
            let r = request(&args.socket, "GET", "/admin/api/online/history")?;
            let list = r["history"].as_array().cloned().unwrap_or_default();
            if list.is_empty() {
                println!("Nothing played yet.");
            }
            print_videos(&list);
        }
        Cmd::Radio(RadioCmd::Search { query, country, tag, limit }) => {
            let mut path = format!("/admin/api/radio/search?q={}&limit={limit}", percent_encode(&query.join(" ")));
            if let Some(c) = country {
                path.push_str(&format!("&country={}", percent_encode(&c)));
            }
            if let Some(t) = tag {
                path.push_str(&format!("&tag={}", percent_encode(&t)));
            }
            let r = request(&args.socket, "GET", &path)?;
            let list = r["stations"].as_array().cloned().unwrap_or_default();
            if list.is_empty() {
                println!("Nothing found.");
            }
            for s in &list {
                println!("{}  {}", s["uuid"].as_str().unwrap_or("-"), station_line(s));
            }
        }
        Cmd::Radio(RadioCmd::Play { station, name, force }) => {
            let mut body = serde_json::json!({"force": force});
            match station.as_deref().map(str::trim) {
                None => {}
                Some(s) if s.contains("://") => {
                    body["url"] = s.into();
                    if let Some(n) = name {
                        body["name"] = n.into();
                    }
                }
                Some(s) => match s.parse::<u32>() {
                    Ok(n) => body["number"] = n.into(),
                    Err(_) => body["uuid"] = s.into(),
                },
            }
            let st = request_with(&args.socket, "POST", "/admin/api/radio/play", body.to_string().as_bytes())?;
            println!("Playing \"{}\".", st["radio"]["station"]["name"].as_str().unwrap_or("?"));
        }
        Cmd::Keys { cmd } => keys::run(&args.socket, cmd)?,
        Cmd::Do { action } => keys::act(&args.socket, &action)?,
        Cmd::Press { key } => keys::press(&args.socket, &key)?,
        Cmd::Info(InfoCmd::List) => {
            let r = request(&args.socket, "GET", "/admin/api/info")?;
            let pages = r["pages"].as_array().cloned().unwrap_or_default();
            if pages.is_empty() {
                println!("No pages. Set one up in the app (Settings, Information pages).");
            }
            for (i, p) in pages.iter().enumerate() {
                let on = r["shown"]["page"].as_u64() == Some(i as u64);
                let name = p["name"].as_str().filter(|n| !n.is_empty()).unwrap_or("(no name)");
                println!("{:>2}  {name}{}", i + 1, if on { "  (on the TV)" } else { "" });
                for (j, item) in p["items"].as_array().into_iter().flatten().enumerate() {
                    println!("      {}  {}", j + 1, info_item(item));
                }
            }
        }
        Cmd::Info(InfoCmd::Show { page, item, force }) => {
            let body = serde_json::json!({"page": page - 1, "item": item.map(|i| i - 1), "force": force});
            request_with(&args.socket, "POST", "/admin/api/info/show", body.to_string().as_bytes())?;
            println!("Page {page} is on the TV.");
        }
        Cmd::Info(InfoCmd::Hide) => {
            request(&args.socket, "POST", "/admin/api/info/hide")?;
        }
        Cmd::Info(InfoCmd::Picture { file, page, item, view }) => {
            let mut path = format!("/admin/api/info/image?page={}", page - 1);
            for (k, v) in [("item", item), ("view", view)] {
                if let Some(v) = v {
                    path.push_str(&format!("&{k}={}", v - 1));
                }
            }
            std::fs::write(&file, request_bytes(&args.socket, "GET", &path, &[])?)
                .with_context(|| format!("cannot write {}", file.display()))?;
        }
        Cmd::Info(InfoCmd::Settings) => {
            let r = request(&args.socket, "GET", "/admin/api/info")?;
            let keep = serde_json::json!({"pages": r["pages"], "close_after": r["close_after"]});
            println!("{}", serde_json::to_string_pretty(&keep)?);
        }
        Cmd::Info(InfoCmd::Restore { file }) => {
            let text = std::fs::read(&file).with_context(|| format!("cannot read {}", file.display()))?;
            let r = request_with(&args.socket, "PUT", "/admin/api/info", &text)?;
            println!("{} pages.", r["pages"].as_array().map_or(0, Vec::len));
        }
        Cmd::Web(WebCmd::List) => {
            let r = request(&args.socket, "GET", "/admin/api/web/bookmarks")?;
            let list = r["bookmarks"].as_array().cloned().unwrap_or_default();
            if list.is_empty() {
                println!("No saved pages.");
            }
            for b in &list {
                let mut extra = String::new();
                if b["play"] == "mpv" {
                    extra.push_str("  [mpv]");
                }
                if b["start"] == "auto" {
                    extra.push_str("  [starts by itself]");
                }
                if b["fullscreen"] != "auto" {
                    extra.push_str(&format!("  [full screen: {}]", b["fullscreen"].as_str().unwrap_or("?")));
                }
                println!(
                    "{:>3}  {}  {}{extra}",
                    b["id"],
                    b["name"].as_str().unwrap_or("?"),
                    b["url"].as_str().unwrap_or("?")
                );
            }
        }
        Cmd::Web(WebCmd::Open { page, force }) => {
            let mut body = serde_json::json!({"force": force});
            match page.as_deref().map(str::trim) {
                None => {}
                Some(p) => match p.parse::<u64>() {
                    Ok(n) => body["bookmark"] = n.into(),
                    Err(_) => body["url"] = p.into(),
                },
            }
            let st = request_with(&args.socket, "POST", "/admin/api/web/play", body.to_string().as_bytes())?;
            let w = &st["web"];
            println!("Opened \"{}\".", w["name"].as_str().or(w["url"].as_str()).unwrap_or("?"));
        }
        Cmd::Web(WebCmd::Add { name, url, fullscreen, mpv, auto }) => {
            let body = serde_json::json!({"name": name, "url": url, "fullscreen": fullscreen,
                                          "play": if mpv { "mpv" } else { "browser" },
                                          "start": if auto { "auto" } else { "confirm" }});
            let b = request_with(&args.socket, "POST", "/admin/api/web/bookmarks", body.to_string().as_bytes())?;
            println!("Added as number {}.", b["id"]);
        }
        Cmd::Web(WebCmd::Watch) => {
            request(&args.socket, "POST", "/admin/api/web/watch")?;
        }
        Cmd::Web(WebCmd::Remove { number }) => {
            request(&args.socket, "DELETE", &format!("/admin/api/web/bookmarks/{number}"))?;
        }
        Cmd::Web(WebCmd::Fullscreen { on }) => {
            let body = serde_json::json!({"on": on == "on"});
            request_with(&args.socket, "POST", "/admin/api/web/fullscreen", body.to_string().as_bytes())?;
        }
        Cmd::Web(WebCmd::Zoom { step }) => {
            let body = serde_json::json!({"zoom": step});
            let r = request_with(&args.socket, "POST", "/admin/api/web/input", body.to_string().as_bytes())?;
            println!("{} %", r["zoom"]);
        }
        Cmd::Radio(RadioCmd::Stop) => {
            request(&args.socket, "POST", "/admin/api/radio/stop")?;
        }
        Cmd::Radio(RadioCmd::Favourites { cmd: None | Some(FavouritesCmd::List) }) => {
            let r = request(&args.socket, "GET", "/admin/api/radio/stations")?;
            let list = r["stations"].as_array().cloned().unwrap_or_default();
            if list.is_empty() {
                println!("No favourites.");
            }
            for (i, s) in list.iter().enumerate() {
                println!("{:>3}  {}", i + 1, station_line(s));
            }
        }
        Cmd::Radio(RadioCmd::Favourites { cmd: Some(FavouritesCmd::Add { station, name }) }) => {
            let mut body = if station.contains("://") {
                serde_json::json!({"url": station, "name": name.clone().unwrap_or_default()})
            } else {
                // Look the station up: a favourite or recent one has it, else the directory.
                let r = request(&args.socket, "GET", "/admin/api/radio/recent")?;
                let known =
                    r["recent"].as_array().and_then(|l| l.iter().find(|s| s["uuid"] == station.as_str()).cloned());
                match known {
                    Some(s) => s,
                    None => {
                        let r = request(
                            &args.socket,
                            "GET",
                            &format!("/admin/api/radio/search?uuid={}", percent_encode(&station)),
                        )?;
                        r["stations"].as_array().and_then(|l| l.first().cloned()).context("no such station")?
                    }
                }
            };
            if let Some(n) = name {
                body["name"] = n.into();
            }
            if let Some(o) = body.as_object_mut() {
                for k in ["fav_id", "has_logo", "played"] {
                    o.remove(k);
                }
            }
            let s = request_with(&args.socket, "POST", "/admin/api/radio/stations", body.to_string().as_bytes())?;
            println!("Added \"{}\".", s["name"].as_str().unwrap_or("?"));
        }
        Cmd::Radio(RadioCmd::Favourites { cmd: Some(FavouritesCmd::Remove { number }) }) => {
            let r = request(&args.socket, "GET", "/admin/api/radio/stations")?;
            let list = r["stations"].as_array().cloned().unwrap_or_default();
            let s = number.checked_sub(1).and_then(|i| list.get(i)).context("no favourite with that number")?;
            request(&args.socket, "DELETE", &format!("/admin/api/radio/stations/{}", s["fav_id"]))?;
            println!("Removed \"{}\".", s["name"].as_str().unwrap_or("?"));
        }
        Cmd::Radio(RadioCmd::Recent) => {
            let r = request(&args.socket, "GET", "/admin/api/radio/recent")?;
            let list = r["recent"].as_array().cloned().unwrap_or_default();
            if list.is_empty() {
                println!("Nothing played yet.");
            }
            for s in &list {
                println!("{}  {}", when(&s["played"]), station_line(s));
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

/// A teletext row for the terminal: block mosaics (private use characters
/// U+E200 to U+E27F, 6 bits) as the nearest block character.
fn teletext_plain(text: &str) -> String {
    text.chars()
        .map(|c| match u32::from(c) {
            m @ 0xE200..=0xE27F => {
                let bits = (m & 0x3f) as u8;
                match (bits & 0b11 != 0, bits & 0b11_0000 != 0, bits) {
                    (_, _, 0) => ' ',
                    (_, _, 63) => '█',
                    (true, false, _) => '▀',
                    (false, true, _) => '▄',
                    _ => '▒',
                }
            }
            _ => c,
        })
        .collect()
}
