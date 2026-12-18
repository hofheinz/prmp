//! prmpd: the prmp music player daemon.

mod admin;
mod api;
mod artist_images;
mod auth;
mod config;
mod devices;
mod display;
mod lights;
mod lyrics;
mod metadata;
mod net;
mod netfilter;
mod online;
mod places;
mod player;
mod playlists;
mod power;
mod radio;
mod recordings;
mod sandbox;
mod scan;
mod screen_guide;
mod state;
mod tls;
mod tv;
mod tv_guide;
mod tv_guide_update;
mod video;
mod watch;
mod web;
mod xmltv;

pub use scan::ScanControl;

use clap::Parser;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

#[derive(Parser)]
#[command(version, about = "prmp music player daemon")]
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
            Some(from) => println!(
                "{}: updated from format version {from} to {} (the old file is {}.v{from})",
                config_path.display(),
                config::CONFIG_VERSION,
                config_path.display()
            ),
            None => println!("{}: already format version {}", config_path.display(), config::CONFIG_VERSION),
        }
        return Ok(());
    }
    let mut cfg = config::Config::load(&config_path)?;
    cfg.mpv.resolve_program();
    tracing::info!("mpv: {}", cfg.mpv.program.display());
    if user {
        cfg.use_user_dirs();
        tracing::info!(
            "configuration {}, state {}, admin socket {}",
            config_path.display(),
            cfg.state.dir.display(),
            cfg.network.admin_socket.display()
        );
    }
    tokio::runtime::Builder::new_multi_thread().enable_all().build()?.block_on(run(args, cfg))
}

async fn run(args: Args, mut cfg: config::Config) -> anyhow::Result<()> {
    tracing::info!("prmpd {} starting", env!("CARGO_PKG_VERSION"));
    // The TV on the Pi's second HDMI port: sound and CEC follow the picture.
    if !args.no_display {
        if let Ok(out) = prmp_display::output(cfg.display.connector.as_deref()) {
            let d = config::Config::default();
            devices::follow_hdmi_port(
                &out.connector,
                &mut cfg.audio.device,
                &mut cfg.cec.device,
                (&d.audio.device, &d.cec.device),
            );
        }
    }
    std::fs::create_dir_all(&cfg.state.dir)?;
    std::fs::create_dir_all(&cfg.state.cache_dir)?;
    let identity = Arc::new(tls::Identity::load_or_create(&cfg.state.dir)?);
    tracing::info!("TLS certificate fingerprint {}", identity.fingerprint_short());
    let db = Arc::new(state::StateDb::open(&cfg.state.dir.join("state.db"))?);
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

    // Lights: the Zigbee stick is looked for now, before the sandbox.
    let zigbee = cfg.lights.zigbee_path();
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

    // Event loops.
    {
        let p = player.clone();
        tokio::spawn(async move {
            while let Some(ev) = engine_rx.recv().await {
                p.on_engine_event(ev).await;
            }
        });
    }
    {
        let p = player.clone();
        let display = display.clone();
        tokio::spawn(async move {
            while let Some(ev) = bus_rx.recv().await {
                if let prmp_cec::BusEvent::AddressChanged(Some(_)) = ev {
                    if !p.video_active() {
                        display.refresh();
                    }
                }
                p.on_bus_event(ev).await;
            }
        });
    }
    {
        let power = power.clone();
        tokio::spawn(async move {
            let mut t = tokio::time::interval(Duration::from_secs(30));
            loop {
                t.tick().await;
                let p = power.clone();
                let _ = tokio::task::spawn_blocking(move || p.idle_tick_blocking()).await;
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
        rec.set_notify(move || p.emit(serde_json::json!({"type": "recordings"})));
        tokio::spawn(rec.run());
    }
    let app = api::AppState {
        player: player.clone(),
        auth: auth.clone(),
        covers,
        scan: scan.clone(),
        meta: meta.clone(),
        net,
        artist_images,
    };
    // The TV guide: fetched by schedule only if an admin device set an
    // address and switched automatic updates on.
    if let Some(ch) = player.videos().and_then(|v| v.channels.clone()) {
        let p = player.clone();
        let emit: tv_guide_update::Emit = Arc::new(move |v| p.emit(v));
        tokio::spawn(tv_guide_update::schedule(ch, app.net.clone(), emit));
    }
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
    let admin_router = admin::router(admin::AdminState {
        app,
        identity,
        filter: filter.clone(),
        port,
        pairing_minutes: cfg.security.pairing_minutes,
    });

    // Sandbox: from here on, no new files outside these paths, no new TCP
    // listeners and no outgoing TCP connections.
    if cfg.security.sandbox {
        let mut rw = vec![
            cfg.state.dir.clone(),
            cfg.state.cache_dir.clone(),
            meta.root().to_path_buf(),
            "/dev/snd".into(),
            "/dev/dri".into(),
        ];
        rw.push(cfg.cec.device.clone());
        if let Some(z) = &zigbee {
            rw.push(z.clone());
        }
        if let Some(parent) = sock.parent() {
            rw.push(parent.to_path_buf());
        }
        // mpv runs inside the same sandbox: it reads the videos, writes its
        // control socket and caches in the state and cache directories, and
        // opens /dev/null for its standard input.
        rw.push("/dev/null".into());
        if let Some(dir) = player.videos().and_then(|v| v.recorder.as_ref().map(|r| r.dir().to_path_buf())) {
            rw.push(dir);
        }
        let mut ro: Vec<std::path::PathBuf> = vec!["/usr".into(), "/etc".into(), "/proc".into(), "/sys".into()];
        if cfg.music.enabled {
            ro.push(cfg.music.path.clone());
        }
        if cfg.video.enabled {
            ro.push(cfg.video.path.clone());
        }
        // Hardware video decoding (the Pi 5's HEVC decoder through V4L2,
        // frames in DMA buffers); udev's database names the devices.
        if cfg.video.enabled || cfg.live_tv.enabled || player.online().is_some() {
            rw.extend(hw_decoder_devices());
            rw.push("/dev/dma_heap".into());
            ro.push("/run/udev".into());
        }
        // Shared libraries for mpv (and Python for yt-dlp, under /usr).
        if cfg.video.enabled || cfg.online_video.enabled || radio.is_some() {
            ro.push("/lib".into());
        }
        // The MQTT broker for Zigbee2MQTT is the only outgoing connection.
        let mut connect_tcp = if cfg.lights.mqtt() { vec![cfg.lights.mqtt_port] } else { vec![] };
        // Live TV over http(s)/rtsp (multicast needs no TCP).
        if cfg.live_tv.enabled {
            connect_tcp.extend(&cfg.live_tv.tcp_ports);
        }
        // Online videos: yt-dlp and mpv fetch pages and streams (https).
        if player.online().is_some() {
            connect_tcp.extend(&cfg.online_video.tcp_ports);
        }
        // Internet radio: mpv receives the streams (often on other ports
        // than 80 and 443).
        if radio.is_some() {
            connect_tcp.extend(&cfg.radio.tcp_ports);
        }
        // The TV guide, film details and pictures of artists, fetched when
        // asked or by the guide's schedule (https).
        if cfg.downloads.enabled {
            connect_tcp.extend(&cfg.downloads.tcp_ports);
        }
        // Web pages (§8.15): the browser and its compositor run inside the
        // same sandbox. They need shared memory, temporary files, random
        // numbers, the input devices and the web's ports.
        if player.web().is_some() {
            for p in ["/tmp", "/dev/shm", "/dev/urandom", "/dev/random", "/dev/input", "/dev/tty"] {
                rw.push(p.into());
            }
            for p in ["/lib", "/run/udev", "/run/seatd.sock", "/var/lib/fontconfig"] {
                ro.push(p.into());
            }
            connect_tcp.extend(&cfg.web.tcp_ports);
        }
        if let Err(e) = sandbox::restrict(&sandbox::Paths { read_only: ro, read_write: rw, connect_tcp }) {
            tracing::warn!("sandbox setup failed: {e}");
        }
    }

    if cfg.music.enabled && cfg.music.scan_on_start {
        scan.start(player.clone());
    }
    if let Some(v) = &videos {
        if cfg.video.scan_on_start && v.has_library {
            let p = player.clone();
            let v = v.clone();
            tokio::spawn(async move { video::rescan(&p, &v, false).await });
        }
    }
    // Changes in the libraries (new albums, films): rescan by themselves.
    let mut watchers = Vec::new();
    let ignore: Vec<std::path::PathBuf> =
        [Some(cfg.state.dir.clone()), Some(cfg.metadata_dir()), cfg.recordings.path.clone()]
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
    for l in listeners {
        tokio::spawn(api::serve_tls(l, filter.clone(), tls_cfg.clone(), router.clone()));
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

/// The V4L2 video and media controller devices (hardware decoders).
fn hw_decoder_devices() -> Vec<PathBuf> {
    let Ok(dir) = std::fs::read_dir("/dev") else { return vec![] };
    let mut v: Vec<PathBuf> = dir
        .flatten()
        .filter(|e| {
            let n = e.file_name();
            let n = n.to_string_lossy();
            let num =
                |p: &str| n.strip_prefix(p).is_some_and(|r| !r.is_empty() && r.bytes().all(|b| b.is_ascii_digit()));
            num("video") || num("media")
        })
        .map(|e| e.path())
        .collect();
    v.sort();
    v
}
