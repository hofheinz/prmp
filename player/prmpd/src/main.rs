//! prmpd: the prmp music player daemon.
//!
//! Start-up order (in [`run`]): configuration (`config.rs`, migrated in
//! memory if older), state and cache directories, TLS identity, `state.db`,
//! the music library index, metadata folder, display, videos (mpv), lights,
//! CEC and power, internet radio, the audio engine and the [`player::Player`]
//! that owns them; then the API listeners and the admin socket are bound,
//! and only then the Landlock sandbox is applied (`sandbox.rs`), so that
//! everything opened before stays usable and nothing new outside the
//! allowed paths and ports can be. Scans and the folder watchers start last.
//!
//! Threads: one multi-threaded tokio runtime. Blocking work (SQLite,
//! files, CEC, HTTP downloads) runs in `spawn_blocking`; the audio engine
//! and the CEC reader have their own threads and report through channels
//! that the event loops here pass to the player.
//!
//! Other programs prmpd runs, all inside its sandbox, with arguments
//! passed as such (never pasted into a shell command): mpv (videos, live
//! TV, radio; JSON IPC over a Unix socket, `video/mpv.rs`), yt-dlp
//! (`online.rs`), ffmpeg (recordings, `recordings.rs`), and the web
//! browser in its compositor (`web.rs`).
//!
//! Files are created private (umask 077). SIGTERM or SIGINT saves the
//! position, ends mpv, the radio and the browser, and gives the display
//! back.

mod actions;
mod api;
mod ard_guide;
mod artist_images;
mod ass;
mod auth;
mod clock;
mod config;
mod devices;
mod display;
mod dvb_guide;
mod guide_common;
mod guide_images;
mod guide_kind;
mod guide_page;
mod info;
mod input;
mod job;
mod keys;
mod lights;
mod lyrics;
mod mediathek;
mod metadata;
mod net;
mod netfilter;
mod online;
mod parts;
mod places;
mod player;
mod playlists;
mod power;
mod radio;
mod reach;
mod recordings;
mod sandbox;
mod scan;
mod screen_guide;
mod srg;
mod state;
mod teletext;
mod tv;
mod tv_guide;
mod tv_guide_update;
mod util;
mod video;
mod web;
mod words;
mod xmltv;

// What prmpd has in common with the photo service of a computer.
use prmp_serve::{db, files, photos, system, tls, watch};

pub use scan::ScanControl;

use clap::Parser;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

#[derive(Parser)]
#[command(version, about = "The prmp media player daemon")]
struct Args {
    /// Configuration file (default: $XDG_CONFIG_HOME/prmp/prmp.toml when a
    /// user starts prmpd and has one, else /etc/prmp/prmp.toml).
    #[arg(short, long, env = "PRMP_CONFIG")]
    config: Option<PathBuf>,
    /// Discard audio instead of using ALSA (testing without audio hardware).
    #[arg(long)]
    null_output: bool,
    /// Do not use HDMI-CEC.
    #[arg(long)]
    no_cec: bool,
    /// Do not take over the display.
    #[arg(long)]
    no_display: bool,
    /// Rewrite an older configuration file in the current format (the old
    /// one is kept next to it) and exit.
    #[arg(long)]
    migrate_config: bool,
    /// Print the titles prmpd reads from a disc image (Blu-ray playlists or
    /// DVD titles) and exit.
    #[arg(long, value_name = "IMAGE")]
    disc_titles: Option<PathBuf>,
}

fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .init();
    // Files we create are private.
    // SAFETY: umask has no memory-safety implications.
    unsafe { libc::umask(0o077) };
    let args = Args::parse();
    if let Some(image) = &args.disc_titles {
        print!("{}", video::describe_disc(image));
        return Ok(());
    }
    let (config_path, user) = places::config(args.config.clone());
    if args.migrate_config {
        match config::Config::migrate_file(&config_path)? {
            Some(m) => {
                println!(
                    "{}: updated from format version {} to {} (the old file is {})",
                    config_path.display(),
                    m.from,
                    config::CONFIG_VERSION,
                    m.backup.display()
                );
                if let Some(note) = &m.put_back {
                    println!("  note: {note}");
                }
                // So that a part switched on unexpectedly is seen here.
                for (on, what) in [(true, "on"), (false, "off")] {
                    let names: Vec<String> = m
                        .parts
                        .iter()
                        .filter(|p| p.on == on)
                        .map(|p| if p.added { format!("{} (new setting)", p.name) } else { p.name.clone() })
                        .collect();
                    if !names.is_empty() {
                        println!("  {what}: {}", names.join(", "));
                    }
                }
            }
            None => println!("{}: already format version {}", config_path.display(), config::CONFIG_VERSION),
        }
        return Ok(());
    }
    let mut cfg = config::Config::load(&config_path)?;
    cfg.mpv.resolve_program();
    log_mpv(&cfg.mpv.program);
    if user {
        cfg.use_user_dirs();
    }
    tracing::info!(
        "configuration {}, state {}, admin socket {}",
        config_path.display(),
        cfg.state.dir.display(),
        cfg.network.admin_socket.display()
    );
    let named = |on: bool| {
        let names: Vec<&str> = cfg.switches().into_iter().filter(|(_, x)| *x == on).map(|(n, _)| n).collect();
        if names.is_empty() { "nothing".into() } else { names.join(", ") }
    };
    tracing::info!("on: {}; off: {}", named(true), named(false));
    tracing::info!("prmpd {} starting", env!("CARGO_PKG_VERSION"));
    // SAFETY: geteuid only reads the process's user ID.
    if unsafe { libc::geteuid() } == 0 {
        tracing::warn!(
            "running as root: prmpd needs no privileges; run it as its own user (the package's service does, as \"prmp\")"
        );
    }
    // The TV on the Pi's second HDMI port: sound and CEC follow the picture.
    // A connector named in the configuration counts even while the TV is
    // off (or does not answer on HDMI), else the one a TV is plugged into.
    if !args.no_display {
        // A mistyped name: say which there are.
        if let Some(name) = &cfg.display.connector {
            let all = prmp_display::connectors();
            if !all.is_empty() && !all.iter().any(|(n, _)| n == name) {
                let names: Vec<String> =
                    all.iter().map(|(n, on)| if *on { format!("{n} (connected)") } else { n.clone() }).collect();
                tracing::warn!("[display] connector {name:?} does not exist; this Pi has {}", names.join(", "));
            }
        }
        let port = cfg.display.connector.clone().or_else(|| prmp_display::output(None).ok().map(|o| o.connector));
        if let Some(port) = port {
            let d = config::Config::default();
            devices::follow_hdmi_port(
                &port,
                &mut cfg.audio.device,
                &mut cfg.cec.device,
                (&d.audio.device, &d.cec.device),
            );
        }
    }
    // Folders prmpd writes to must exist before the sandbox names them.
    std::fs::create_dir_all(&cfg.state.dir)?;
    std::fs::create_dir_all(&cfg.state.cache_dir)?;
    let _ = std::fs::create_dir_all(cfg.metadata_dir());
    if let Some(parent) = cfg.network.admin_socket.parent() {
        std::fs::create_dir_all(parent)?;
    }
    if cfg.live_tv.enabled
        && let Some(dir) = cfg.recordings.dir()
        && let Err(e) = std::fs::create_dir_all(dir)
    {
        tracing::warn!("recordings folder {}: {e}", dir.display());
    }
    if cfg.photos.enabled {
        let _ = std::fs::create_dir_all(cfg.photo_albums_dir());
        // Not the library itself: its disk may not be mounted.
        for folder in cfg.photos.written().iter().filter(|_| cfg.photos.path.is_dir()) {
            let _ = std::fs::create_dir_all(folder);
        }
    }
    // Lights: the Zigbee stick is looked for now, before the sandbox.
    let zigbee = cfg.lights.zigbee_path();
    // Sandbox (DESIGN.md §5.4): applied before the runtime starts its threads, so that
    // every thread and every program started later is confined. Landlock
    // works per thread: a rule set applied later would confine only the
    // thread that applies it.
    if cfg.security.sandbox {
        if let Err(e) = sandbox::restrict(&sandbox_paths(&cfg, zigbee.as_deref())) {
            tracing::warn!("sandbox setup failed: {e}");
        }
    } else {
        tracing::warn!("[security] sandbox = false: running without the Landlock sandbox");
    }
    tokio::runtime::Builder::new_multi_thread().enable_all().build()?.block_on(run(args, config_path, cfg, zigbee))
}

/// What prmpd (and every program it starts) may still reach once the
/// sandbox is applied: no new files outside these paths, no TCP listeners
/// but the API's, and no outgoing TCP connections but to these ports.
fn sandbox_paths(cfg: &config::Config, zigbee: Option<&std::path::Path>) -> sandbox::Paths {
    let videos = cfg.video.enabled || cfg.live_tv.enabled || cfg.online_video.enabled;
    let mut rw = vec![
        cfg.state.dir.clone(),
        cfg.state.cache_dir.clone(),
        cfg.metadata_dir(),
        "/dev/snd".into(),
        "/dev/dri".into(),
    ];
    rw.push(cfg.cec.device.clone());
    // Remote controls of the player's own: their device nodes, read and
    // taken (an ioctl, which Landlock counts as writing).
    if cfg.input.enabled {
        rw.push("/dev/input".into());
    }
    if let Some(z) = zigbee {
        rw.push(z.to_path_buf());
    }
    if let Some(parent) = cfg.network.admin_socket.parent() {
        rw.push(parent.to_path_buf());
    }
    // mpv runs inside the same sandbox: it reads the videos, writes its
    // control socket and caches in the state and cache directories, and
    // opens /dev/null for its standard input.
    rw.push("/dev/null".into());
    if cfg.live_tv.enabled
        && let Some(dir) = cfg.recordings.dir()
    {
        rw.push(dir.clone());
    }
    let mut ro: Vec<PathBuf> = ["/usr", "/bin", "/sbin", "/lib", "/etc", "/proc", "/sys"].map(PathBuf::from).to_vec();
    if cfg.music.enabled {
        ro.push(cfg.music.path.clone());
    }
    if cfg.video.enabled {
        ro.push(cfg.video.path.clone());
    }
    // Photos are only read; new files go into the folder for uploads, and
    // copies of libraries into theirs.
    if cfg.photos.enabled {
        ro.push(cfg.photos.path.clone());
        rw.push(cfg.photo_albums_dir());
        rw.extend(cfg.photos.written());
    }
    // Hardware video decoding (the Pi 5's HEVC decoder through V4L2,
    // frames in DMA buffers); udev's database names the devices.
    if videos {
        rw.extend(sandbox::hw_decoder_devices());
        rw.push("/dev/dma_heap".into());
        ro.push("/run/udev".into());
    }
    // mpv and yt-dlp given with a path outside the system folders: their
    // folder, read-only.
    let programs = [cfg.mpv.program.to_string_lossy().into_owned(), cfg.online_video.yt_dlp.clone()];
    for program in programs.iter().filter(|p| p.contains('/')) {
        if let Ok(p) = std::fs::canonicalize(program)
            && let Some(dir) = p.parent()
        {
            ro.push(dir.to_path_buf());
        }
    }
    // yt-dlp's cookie file, read-only: prmpd copies it into its cache for
    // each use. A rule for the file itself (/etc is readable anyway); one
    // put in place of it later needs a restart.
    if cfg.online_video.enabled && !cfg.online_video.cookies.trim().is_empty() {
        ro.push(PathBuf::from(cfg.online_video.cookies.trim()));
    }
    // Fonts for mpv's on-screen display and the browser.
    if videos || cfg.web.enabled {
        ro.extend(sandbox::FONT_CACHES.map(PathBuf::from));
    }
    // The MQTT broker for Zigbee2MQTT; each part switched on below adds
    // the ports it needs.
    let mut connect_tcp = if cfg.lights.mqtt() { vec![cfg.lights.mqtt_port] } else { vec![] };
    // Live TV over http(s)/rtsp (multicast needs no TCP).
    if cfg.live_tv.enabled {
        connect_tcp.extend(&cfg.live_tv.tcp_ports);
    }
    // Online videos: yt-dlp and mpv fetch pages and streams (https).
    if cfg.online_video.enabled {
        connect_tcp.extend(&cfg.online_video.tcp_ports);
    }
    // Internet radio: mpv receives the streams (often on other ports
    // than 80 and 443).
    if cfg.radio.enabled {
        connect_tcp.extend(&cfg.radio.tcp_ports);
    }
    // The TV guide, film details and pictures of artists, fetched when
    // asked or by the guide's schedule (https).
    if cfg.downloads.enabled {
        connect_tcp.extend(&cfg.downloads.tcp_ports);
    }
    // Web pages (DESIGN.md §8.13): the browser and its compositor get a narrower
    // sandbox of their own (`web::browser_paths`) inside this one, so this
    // one must allow what that one does.
    if cfg.web.enabled {
        let web = web::browser_paths(&cfg.web, &cfg.state.dir.join("web"), &cfg.state.cache_dir.join("web"));
        rw.extend(web.read_write);
        ro.extend(web.read_only);
        connect_tcp.extend(web.connect_tcp);
    }
    connect_tcp.sort_unstable();
    connect_tcp.dedup();
    let bind_tcp = cfg.network.listen.iter().map(|a| a.port()).collect();
    sandbox::Paths { read_only: ro, read_write: rw, connect_tcp, bind_tcp }
}

/// The parts switched on or off in the configuration since prmpd last ran,
/// for the log: `prmpd` itself never writes that file, so this dates a
/// change nobody remembers making.
fn switched_since_last_start(db: &state::StateDb, cfg: &config::Config) -> Option<String> {
    const KEY: &str = "config_switches";
    let now = cfg.switches();
    let last: std::collections::BTreeMap<String, bool> = db.get(KEY).unwrap_or_default();
    if let Err(e) = db.put(KEY, &now) {
        tracing::warn!("state.db: {e}");
    }
    // A part this version adds has no earlier state.
    let changed = |on: bool| {
        let names: Vec<&str> =
            now.iter().filter(|(n, x)| **x == on && last.get(**n) == Some(&!on)).map(|(n, _)| *n).collect();
        (!names.is_empty()).then(|| format!("switched {}: {}", if on { "on" } else { "off" }, names.join(", ")))
    };
    let changes: Vec<String> = [true, false].into_iter().filter_map(changed).collect();
    (!changes.is_empty()).then(|| changes.join("; "))
}

/// Which mpv plays, with a word if it is older than prmpd expects (its
/// package is updated apart from prmpd's).
fn log_mpv(program: &std::path::Path) {
    let version = video::mpv::version(program);
    tracing::info!("mpv: {}{}", program.display(), version.map_or(String::new(), |(a, b)| format!(" ({a}.{b})")));
    if version.is_some_and(|v| v < video::mpv::OLDEST) {
        let (a, b) = video::mpv::OLDEST;
        tracing::warn!("mpv is older than {a}.{b}, which prmpd is made for: update the package mpv or prmp-mpv-rpi");
    }
}

/// Whether the program behind `exe` (the link `/proc/self/exe`) was replaced
/// or removed since it started: an update, which counts from the next start.
fn replaced(exe: &std::path::Path) -> bool {
    std::fs::read_link(exe).is_ok_and(|p| p.as_os_str().as_encoded_bytes().ends_with(b" (deleted)"))
}

/// Say once when prmpd was updated and goes on as the version before.
async fn tell_of_update() {
    let mut every = tokio::time::interval(std::time::Duration::from_secs(60));
    loop {
        every.tick().await;
        if replaced("/proc/self/exe".as_ref()) {
            tracing::warn!("prmpd was updated, but {} runs until it is restarted", env!("CARGO_PKG_VERSION"));
            return;
        }
    }
}

async fn run(args: Args, config_path: PathBuf, cfg: config::Config, zigbee: Option<PathBuf>) -> anyhow::Result<()> {
    let host = nix::unistd::gethostname().ok().and_then(|h| h.into_string().ok()).filter(|h| !h.is_empty());
    let identity = tls::Identity::load_or_create(&cfg.state.dir, host.as_deref().unwrap_or("prmp"))?;
    let identity = Arc::new(identity);
    tracing::info!("TLS certificate fingerprint {}", identity.fingerprint_short());
    let db = Arc::new(state::StateDb::open(&cfg.state.dir.join("state.db"))?);
    if let Some(changes) = switched_since_last_start(&db, &cfg) {
        let written = std::fs::metadata(&config_path).and_then(|m| m.modified()).ok();
        let written = written.and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok());
        tracing::info!(
            "since the last start, {changes} ({}, last written {} local time)",
            config_path.display(),
            written.map_or("-".into(), |t| recordings::local_stamp(t.as_secs() as i64).replace('.', ":"))
        );
    }
    let lib = Arc::new(prmp_library::Library::open(&cfg.music.path, cfg.state.cache_dir.join("library.db"))?);
    let covers = Arc::new(prmp_library::Covers::new(cfg.state.cache_dir.join("covers"))?);
    let meta = Arc::new(metadata::MetaStore::open(&cfg.metadata_dir())?);
    tracing::info!("metadata folder {}", meta.root().display());
    let artist_images = Arc::new(artist_images::ArtistImages::open(meta.root(), &cfg.state.cache_dir));
    if let Err(e) = lyrics::move_to_metadata(&db, &lib, &meta) {
        tracing::warn!("lyrics: moving to the metadata folder: {e}");
    }

    // Display: hold a black picture.
    let display =
        Arc::new(display::Display::new(cfg.display.black_screen && !args.no_display, cfg.display.connector.clone()));

    // Videos.
    let videos = if cfg.video.enabled || cfg.live_tv.enabled || cfg.online_video.enabled {
        match video::Videos::new(&cfg, meta.clone()) {
            Ok(v) => Some(Arc::new(v)),
            Err(e) => {
                tracing::warn!("video library unavailable: {e}");
                None
            }
        }
    } else {
        None
    };

    // Lights (the Zigbee stick was looked for before the sandbox).
    let lights = match lights::LightsCtl::new(
        &cfg.lights,
        zigbee.clone(),
        db.clone(),
        lib.clone(),
        &cfg.state.dir,
        &cfg.state.cache_dir,
    ) {
        Ok(l) => l,
        Err(e) => {
            tracing::warn!("lights unavailable: {e}");
            None
        }
    };

    // Devices this user cannot open (a missing group) show in the log.
    devices::check(&devices::wanted(
        cfg.video.enabled || cfg.live_tv.enabled || cfg.online_video.enabled,
        (cfg.cec.enabled && !args.no_cec).then_some(cfg.cec.device.as_path()),
        zigbee.as_deref(),
    ));

    // CEC.
    let (bus_tx, mut bus_rx) = tokio::sync::mpsc::unbounded_channel();
    let cec = if cfg.cec.enabled && !args.no_cec {
        let tx = bus_tx.clone();
        match prmp_cec::Cec::open(
            &cfg.cec.device,
            &cfg.cec.osd_name,
            Arc::new(move |e| {
                let _ = tx.send(e);
            }),
        ) {
            Ok(c) => Some(Arc::new(c)),
            Err(e) => {
                tracing::warn!("HDMI-CEC unavailable ({e}); power and volume control disabled");
                None
            }
        }
    } else {
        None
    };
    let power = Arc::new(power::Power::new(cec, cfg.cec.clone(), display.clone(), cfg.display.idle_off_minutes));

    // Downloads the player makes when asked.
    let net = net::Net::new(&cfg.downloads);

    // Internet radio: needs mpv to receive the streams.
    let radio = if !cfg.radio.enabled {
        None
    } else if !cfg.mpv.program.is_file() {
        tracing::warn!("internet radio unavailable: {} not found (apk add mpv)", cfg.mpv.program.display());
        None
    } else {
        player::radio_ctl::clean_pipes(&cfg.state.cache_dir);
        match radio::Radio::open(&cfg.radio, net.clone(), &cfg.state.dir) {
            Ok(r) => Some(Arc::new(r)),
            Err(e) => {
                tracing::warn!("internet radio unavailable: {e}");
                None
            }
        }
    };

    // Audio.
    let sink: Arc<dyn prmp_audio::SinkFactory> = if args.null_output {
        tracing::warn!("--null-output: audio is discarded");
        Arc::new(prmp_audio::NullFactory)
    } else {
        Arc::new(prmp_audio::AlsaFactory { device: cfg.audio.device.clone() })
    };
    let (player, mut engine_rx) = player::Player::new(
        &cfg,
        lib.clone(),
        power.clone(),
        db.clone(),
        sink,
        display.clone(),
        videos.clone(),
        lights,
        radio.clone(),
    );

    if let Some(l) = &player.lights {
        l.attach(player.events.clone());
    }
    // Teletext: stop collecting for channels no one looks at.
    {
        let p = player.clone();
        tokio::spawn(async move {
            let mut t = tokio::time::interval(Duration::from_secs(30));
            loop {
                t.tick().await;
                p.teletext_sweep();
            }
        });
    }

    // Event loops.
    {
        let p = player.clone();
        tokio::spawn(async move {
            while let Some(ev) = engine_rx.recv().await {
                p.on_engine_event(ev).await;
            }
        });
    }
    // Remote controls: the player's own, and the TV's through CEC.
    if cfg.input.enabled {
        input::start(&cfg.input, player.keys.remotes.clone(), player.keys.sender());
    }
    tokio::spawn(player.clone().keys_run());
    {
        let p = player.clone();
        let display = display.clone();
        tokio::spawn(async move {
            while let Some(ev) = bus_rx.recv().await {
                if let prmp_cec::BusEvent::AddressChanged(Some(_)) = ev
                    && !p.video_active()
                {
                    display.refresh();
                }
                p.on_bus_event(ev).await;
            }
        });
    }
    {
        let player = player.clone();
        tokio::spawn(async move { player.tv_at_start().await });
    }
    tokio::spawn(player.clone().watch_sound());
    {
        let power = power.clone();
        let display = display.clone();
        let player = player.clone();
        tokio::spawn(async move {
            let mut t = tokio::time::interval(Duration::from_secs(30));
            loop {
                t.tick().await;
                let p = power.clone();
                let d = display.clone();
                let went_off = tokio::task::spawn_blocking(move || {
                    let off = p.idle_tick_blocking();
                    d.check_hotplug();
                    off
                })
                .await;
                if went_off.unwrap_or(false) {
                    player.tv_idle_off().await;
                }
                player.note_tv();
            }
        });
    }

    // Network.
    let filter = Arc::new(netfilter::NetFilter::new(&cfg.network.interface, &cfg.network.extra_allowed));
    if cfg.network.interface != "*" && netfilter::interface_networks(&cfg.network.interface).is_empty() {
        tracing::warn!(
            "[network] interface {:?} has no address (yet): apps cannot connect through it; on Wi-Fi only, set it to \"wlan0\" (or \"*\")",
            cfg.network.interface
        );
    }
    let auth = Arc::new(auth::Auth::new(db.clone()));
    let scan = Arc::new(ScanControl::default());
    // Recordings: start planned ones when due; tell the apps of changes.
    if let Some(rec) = player.videos().and_then(|v| v.recorder.clone()) {
        let p = player.clone();
        rec.set_notify(move || p.recordings_changed());
        tokio::spawn(rec.run());
    }
    let guide_images = Arc::new(guide_images::GuideImages::new(&cfg.state.cache_dir, net.clone()));
    player.set_guide_images(guide_images.clone());
    let app = api::AppState {
        player: player.clone(),
        auth: auth.clone(),
        covers,
        scan: scan.clone(),
        meta: meta.clone(),
        guide_images,
        net,
        artist_images,
    };
    // The TV guide: fetched by schedule only if an admin device set an
    // address and switched automatic updates on.
    if let Some(ch) = player.videos().and_then(|v| v.channels.clone()) {
        let p = player.clone();
        let emit: tv_guide_update::Emit = Arc::new(move |v| p.emit(v));
        let busy = player.guide_busy();
        tokio::spawn(app.guide_images.clone().run(ch.clone(), emit.clone()));
        tokio::spawn(tv_guide_update::schedule(ch, app.net.clone(), emit, busy));
    }
    tokio::spawn(tell_of_update());
    let router = api::router(app.clone());
    let tls_cfg = identity.server_config()?;
    let mut listeners = Vec::new();
    for addr in &cfg.network.listen {
        let l = tokio::net::TcpListener::bind(addr).await?;
        tracing::info!("listening on https://{addr} (clients from interface {})", cfg.network.interface);
        listeners.push(l);
    }
    let port = cfg.network.listen[0].port();

    // Admin socket.
    let sock = &cfg.network.admin_socket;
    if let Some(parent) = sock.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let _ = std::fs::remove_file(sock);
    let admin_listener = tokio::net::UnixListener::bind(sock)?;
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(sock, std::fs::Permissions::from_mode(0o600))?;
    }
    let admin_router = api::local(api::AdminState {
        app,
        identity,
        filter: filter.clone(),
        port,
        pairing_minutes: cfg.security.pairing_minutes,
    });

    if cfg.music.enabled && cfg.music.scan_on_start {
        scan.start(player.clone());
    }
    if let Some(v) = &videos
        && cfg.video.scan_on_start
        && v.has_library
    {
        let p = player.clone();
        let v = v.clone();
        tokio::spawn(async move { video::rescan(&p, &v, false).await });
    }
    if let Ok(ph) = player.photos() {
        ph.scan();
    }
    // Changes in the libraries (new albums, films): rescan by themselves.
    let mut watchers = Vec::new();
    let ignore: Vec<std::path::PathBuf> =
        [Some(cfg.state.dir.clone()), Some(cfg.metadata_dir()), cfg.recordings.dir().cloned()]
            .into_iter()
            .flatten()
            .map(|p| watch::real(&p))
            .collect();
    if cfg.music.enabled {
        let (scan, p) = (scan.clone(), player.clone());
        let root = watch::real(&cfg.music.path);
        watchers.extend(watch::spawn("music", root, ignore.clone(), move || scan.start(p.clone())).await);
    }
    if let Some(v) = videos.clone().filter(|v| v.has_library) {
        let p = player.clone();
        let root = watch::real(&cfg.video.path);
        let w = watch::spawn("video", root, ignore.clone(), move || {
            if v.scanning.load(std::sync::atomic::Ordering::SeqCst) {
                return false;
            }
            let (p, v) = (p.clone(), v.clone());
            tokio::spawn(async move { video::rescan(&p, &v, false).await });
            true
        })
        .await;
        watchers.extend(w);
    }
    if let Ok(ph) = player.photos() {
        let scan = ph.clone();
        let (root, albums) = (watch::real(&cfg.photos.path), watch::real(&cfg.photo_albums_dir()));
        let own = [vec![albums.clone()], ignore.clone()].concat();
        watchers.extend(watch::spawn("photos", root, own, move || scan.scan()).await);
        // Album files that another program wrote.
        let w = watch::spawn("photo albums", albums, vec![], move || {
            ph.changed("albums", None);
            true
        });
        watchers.extend(w.await);
    }
    for l in listeners {
        let filter = filter.clone();
        let allowed = move |from, to| filter.allowed(from, to);
        tokio::spawn(tls::serve(l, allowed, tls_cfg.clone(), router.clone()));
    }
    tokio::spawn(async move {
        if let Err(e) = axum::serve(admin_listener, admin_router).await {
            tracing::error!("admin socket: {e}");
        }
    });

    // Run until SIGTERM/SIGINT.
    let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
    tokio::select! {
        _ = tokio::signal::ctrl_c() => {},
        _ = term.recv() => {},
    }
    tracing::info!("shutting down");
    drop(watchers);
    player.save_position();
    player.video_shutdown().await;
    player.radio_shutdown().await;
    player.web_shutdown().await;
    let _ = std::fs::remove_file(sock);
    display.release();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_update_while_it_runs() {
        let dir = tempfile::tempdir().unwrap();
        // The kernel's link says it like this once the file is replaced.
        for (to, gone) in [("/usr/bin/prmpd", false), ("/usr/bin/prmpd (deleted)", true)] {
            let link = dir.path().join(if gone { "new" } else { "same" });
            std::os::unix::fs::symlink(to, &link).unwrap();
            assert_eq!(replaced(&link), gone, "{to}");
        }
        assert!(!replaced(&dir.path().join("none")) && !replaced("/proc/self/exe".as_ref()));
    }

    #[test]
    fn switched_parts_are_reported_once() {
        let dir = tempfile::tempdir().unwrap();
        let db = state::StateDb::open(&dir.path().join("state.db")).unwrap();
        let mut cfg = config::Config::default();
        assert_eq!(switched_since_last_start(&db, &cfg), None, "nothing to compare with yet");
        assert_eq!(switched_since_last_start(&db, &cfg), None);
        (cfg.lights.enabled, cfg.web.enabled, cfg.radio.enabled) = (true, true, false);
        let changes = switched_since_last_start(&db, &cfg);
        assert_eq!(changes.as_deref(), Some("switched on: lights, web; switched off: radio"));
        assert_eq!(switched_since_last_start(&db, &cfg), None);
        // A part an older version did not know.
        db.put("config_switches", &serde_json::json!({"lights": false})).unwrap();
        assert_eq!(switched_since_last_start(&db, &cfg).as_deref(), Some("switched on: lights"));
    }
}
