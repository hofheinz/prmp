//! Keeps the HDMI output showing a plain black picture via DRM/KMS.
//!
//! The player becomes DRM master, scans out one black framebuffer on the
//! connected HDMI connector (keeping the current mode if one is set, to avoid
//! a mode switch), and holds it until dropped. This hides the console, cursor
//! and boot messages; on an OLED, black pixels are simply off.
//!
//! [`BlackScreen`] holds the display; [`output`] only looks (connector,
//! modes, HDR support from the EDID) and needs no DRM master. Only one
//! process can be DRM master: whoever shows video or web pages (mpv, the
//! browser's compositor) needs the [`BlackScreen`] dropped first, and a new
//! one is made afterwards. Needs read and write access to
//! `/dev/dri/card*`; all calls block briefly on the kernel.

#![warn(missing_docs)]

use drm::buffer::DrmFourcc;
use drm::control::{Device as ControlDevice, ModeTypeFlags, connector, crtc, dumbbuffer::DumbBuffer, framebuffer};
use std::fs::{File, OpenOptions};
use std::os::fd::{AsFd, BorrowedFd};
use std::path::{Path, PathBuf};

pub mod edid;
pub use edid::Hdr;

/// Errors from the display.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// A DRM call or reading `/dev/dri` failed, for example because another
    /// process (mpv, the compositor) holds the display.
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    /// No connected HDMI connector with modes (or not the one named), or no
    /// such mode for [`BlackScreen::set_mode`].
    #[error("no DRM device with a connected HDMI output found")]
    NoOutput,
}

/// Result with this crate's [`Error`].
pub type Result<T> = std::result::Result<T, Error>;

struct Card(File);

impl AsFd for Card {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.0.as_fd()
    }
}
impl drm::Device for Card {}
impl ControlDevice for Card {}

/// A black picture on one HDMI connector; released on drop.
pub struct BlackScreen {
    card: Card,
    path: PathBuf,
    connector: connector::Handle,
    crtc: crtc::Handle,
    fb: Option<framebuffer::Handle>,
    buffer: Option<DumbBuffer>,
    mode: drm::control::Mode,
}

fn connector_name(info: &connector::Info) -> String {
    format!("{}-{}", info.interface().as_str(), info.interface_id())
}

fn is_hdmi(info: &connector::Info) -> bool {
    matches!(info.interface(), connector::Interface::HDMIA | connector::Interface::HDMIB)
}

/// One display mode of a connector, as mpv's `--drm-mode` names it.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Mode {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// Exact refresh rate (e.g. 23.976), as mpv computes it.
    pub refresh: f64,
    /// The TV's preferred mode.
    pub preferred: bool,
    /// Whether the mode is interlaced; `refresh` then counts fields.
    pub interlaced: bool,
}

impl Mode {
    /// `3840x2160@23.98`: mpv's `--drm-mode` matches the rate to 0.01 Hz.
    pub fn name(&self) -> String {
        format!("{}x{}@{:.2}", self.width, self.height, self.refresh)
    }

    fn of(m: &drm::control::Mode) -> Mode {
        let (w, h) = m.size();
        let (_, _, htotal) = m.hsync();
        let (_, _, vtotal) = m.vsync();
        let interlaced = m.flags().contains(drm::control::ModeFlags::INTERLACE);
        let mut refresh = if htotal > 0 && vtotal > 0 {
            m.clock() as f64 * 1000.0 / htotal as f64 / vtotal as f64
        } else {
            m.vrefresh() as f64
        };
        if interlaced {
            refresh *= 2.0;
        }
        Mode {
            width: w as u32,
            height: h as u32,
            refresh,
            preferred: m.mode_type().contains(ModeTypeFlags::PREFERRED),
            interlaced,
        }
    }
}

/// Clear what a video player may have left set on the connector (0.8.6):
/// HDR metadata and a colour space, which would keep the TV in HDR for the
/// black screen and the web pages after an HDR film. A driver without
/// these properties is fine; failures are only logged.
fn reset_hdr(card: &Card, connector: connector::Handle) {
    let Ok(props) = card.get_properties(connector) else { return };
    for (&prop, &value) in props.iter() {
        let Ok(info) = card.get_property(prop) else { continue };
        let name = info.name().to_string_lossy();
        // Both default to 0: no metadata blob, the "Default" colour space.
        if (name == "HDR_OUTPUT_METADATA" || name == "Colorspace") && value != 0 {
            match card.set_property(connector, prop, 0) {
                Ok(()) => tracing::info!("display: {name} reset (left over from a video)"),
                Err(e) => tracing::debug!("display: could not reset {name}: {e}"),
            }
        }
    }
}

/// A connected HDMI output: its card, connector and modes.
#[derive(Debug, Clone)]
pub struct Output {
    /// The DRM device, e.g. `/dev/dri/card1` (mpv's `--drm-device`).
    pub card: PathBuf,
    /// The connector, e.g. `HDMI-A-1` (mpv's `--drm-connector`).
    pub connector: String,
    /// In the kernel's order (mpv's mode numbers).
    pub modes: Vec<Mode>,
    /// The HDR signals the TV announces (its EDID).
    pub hdr: Hdr,
}

fn cards() -> Result<Vec<PathBuf>> {
    let mut cards: Vec<PathBuf> = std::fs::read_dir("/dev/dri")?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("card")))
        .collect();
    cards.sort();
    Ok(cards)
}

/// The names of all HDMI connectors (e.g. `HDMI-A-1`, `HDMI-A-2`), with
/// whether a display is connected, on every DRM device: for telling the
/// user which names a setting may take. Needs no DRM master.
pub fn hdmi_connectors() -> Vec<(String, bool)> {
    let mut all = Vec::new();
    for path in cards().unwrap_or_default() {
        let Ok(f) = OpenOptions::new().read(true).open(&path) else { continue };
        let card = Card(f);
        let Ok(res) = card.resource_handles() else { continue };
        for &h in res.connectors() {
            let Ok(info) = card.get_connector(h, false) else { continue };
            if is_hdmi(&info) {
                all.push((connector_name(&info), info.state() == connector::State::Connected));
            }
        }
    }
    all
}

/// The connected HDMI output (optionally the one named), as
/// [`BlackScreen::new`] chooses it. Needs no DRM master.
pub fn output(preferred: Option<&str>) -> Result<Output> {
    for path in cards()? {
        let Ok(f) = OpenOptions::new().read(true).write(true).open(&path) else { continue };
        let card = Card(f);
        let Ok(res) = card.resource_handles() else { continue };
        for &h in res.connectors() {
            let Ok(info) = card.get_connector(h, false) else { continue };
            let name = connector_name(&info);
            if is_hdmi(&info)
                && preferred.is_none_or(|p| p == name)
                && info.state() == connector::State::Connected
                && !info.modes().is_empty()
            {
                let hdr = edid::read(&path, &name).map(|e| edid::hdr(&e)).unwrap_or_default();
                return Ok(Output {
                    card: path,
                    connector: name,
                    modes: info.modes().iter().map(Mode::of).collect(),
                    hdr,
                });
            }
        }
    }
    Err(Error::NoOutput)
}

impl BlackScreen {
    /// Find a connected HDMI connector (optionally the one named, e.g.
    /// `HDMI-A-1`) on any `/dev/dri/card*` and show black on it.
    pub fn new(preferred: Option<&str>) -> Result<Self> {
        for path in cards()? {
            match Self::on_card(&path, preferred) {
                Ok(s) => return Ok(s),
                Err(e) => tracing::debug!("{}: {e}", path.display()),
            }
        }
        Err(Error::NoOutput)
    }

    fn on_card(path: &Path, preferred: Option<&str>) -> Result<Self> {
        let card = Card(OpenOptions::new().read(true).write(true).open(path)?);
        let res = card.resource_handles()?;
        let mut chosen = None;
        for &h in res.connectors() {
            let info = card.get_connector(h, false)?;
            let name = connector_name(&info);
            let wanted = preferred.is_none_or(|p| p == name);
            if is_hdmi(&info) && wanted && info.state() == connector::State::Connected && !info.modes().is_empty() {
                chosen = Some(info);
                break;
            }
        }
        let info = chosen.ok_or(Error::NoOutput)?;
        // Prefer the CRTC already driving this connector, and keep its mode.
        let current = info
            .current_encoder()
            .and_then(|e| card.get_encoder(e).ok())
            .and_then(|e| e.crtc())
            .and_then(|c| card.get_crtc(c).ok());
        let (crtc, mode) = match current.and_then(|c| c.mode().map(|m| (c.handle(), m))) {
            Some(cm) => cm,
            None => {
                let enc = info.encoders().first().ok_or(Error::NoOutput)?;
                let enc = card.get_encoder(*enc)?;
                let crtc = *res.filter_crtcs(enc.possible_crtcs()).first().ok_or(Error::NoOutput)?;
                let mode = info
                    .modes()
                    .iter()
                    .find(|m| m.mode_type().contains(ModeTypeFlags::PREFERRED))
                    .or(info.modes().first())
                    .copied()
                    .ok_or(Error::NoOutput)?;
                (crtc, mode)
            }
        };
        if let Err(e) = drm::Device::acquire_master_lock(&card) {
            tracing::debug!("could not become DRM master ({e}); trying anyway");
        }
        reset_hdr(&card, info.handle());
        let mut s = BlackScreen {
            card,
            path: path.to_path_buf(),
            connector: info.handle(),
            crtc,
            fb: None,
            buffer: None,
            mode,
        };
        s.apply()?;
        let (w, h) = mode.size();
        tracing::info!(
            "black screen on {} {} ({}x{}@{})",
            s.path.display(),
            connector_name(&info),
            w,
            h,
            mode.vrefresh()
        );
        Ok(s)
    }

    fn apply(&mut self) -> Result<()> {
        if self.fb.is_none() {
            let (w, h) = self.mode.size();
            let mut db = self.card.create_dumb_buffer((w as u32, h as u32), DrmFourcc::Xrgb8888, 32)?;
            {
                let mut map = self.card.map_dumb_buffer(&mut db)?;
                map.as_mut().fill(0);
            }
            let fb = self.card.add_framebuffer(&db, 24, 32)?;
            self.fb = Some(fb);
            self.buffer = Some(db);
        }
        self.card.set_crtc(self.crtc, self.fb, (0, 0), &[self.connector], Some(self.mode))?;
        Ok(())
    }

    /// The mode shown, as [`Mode::name`] gives it.
    pub fn mode(&self) -> String {
        Mode::of(&self.mode).name()
    }

    /// Show black in the TV's mode `name` (as [`Mode::name`] gives it);
    /// false if it is shown already. The TV takes a moment to follow.
    pub fn set_mode(&mut self, name: &str) -> Result<bool> {
        if self.mode() == name {
            return Ok(false);
        }
        let info = self.card.get_connector(self.connector, false)?;
        let mode = info
            .modes()
            .iter()
            .find(|m| !Mode::of(m).interlaced && Mode::of(m).name() == name)
            .copied()
            .ok_or(Error::NoOutput)?;
        if let Some(fb) = self.fb.take() {
            let _ = self.card.destroy_framebuffer(fb);
        }
        if let Some(db) = self.buffer.take() {
            let _ = self.card.destroy_dumb_buffer(db);
        }
        self.mode = mode;
        self.apply()?;
        tracing::info!("display mode {name}");
        Ok(true)
    }

    /// Let another program (mpv) take the output, keeping this black
    /// picture and the device open (0.8.23). Removing the picture on
    /// screen made the kernel switch the output off, and once no program
    /// had the device open it brought its console back (in its own mode):
    /// the TV resynced, two or three times per change of video. Kept, mpv
    /// starts in the mode shown, and shows this picture again when it ends
    /// (it restores what it found).
    pub fn yield_output(&mut self) {
        let _ = drm::Device::release_master_lock(&self.card);
    }

    /// Take the output back after [`BlackScreen::yield_output`], in the
    /// mode it has now (no mode change if the program kept ours). Fails
    /// ([`Error::Io`]) while the program still holds it.
    pub fn take_back(&mut self) -> Result<()> {
        drm::Device::acquire_master_lock(&self.card)?;
        let now = self.card.get_crtc(self.crtc).ok().and_then(|c| c.mode());
        if let Some(m) = now
            && Mode::of(&m).name() != self.mode()
        {
            if let Some(fb) = self.fb.take() {
                let _ = self.card.destroy_framebuffer(fb);
            }
            if let Some(db) = self.buffer.take() {
                let _ = self.card.destroy_dumb_buffer(db);
            }
            self.mode = m;
        }
        reset_hdr(&self.card, self.connector);
        self.apply()
    }

    /// Re-apply the black picture, e.g. after a hotplug event.
    pub fn refresh(&mut self) -> Result<()> {
        self.apply()
    }

    /// Whether a display is plugged in (and on, for TVs that drop hotplug
    /// in standby) at this output, as the kernel last saw it.
    pub fn connected(&self) -> bool {
        self.card.get_connector(self.connector, false).is_ok_and(|i| i.state() == connector::State::Connected)
    }

    /// Stop sending a picture (the CRTC is switched off; the TV sees no
    /// signal). [`BlackScreen::refresh`] brings the black picture back.
    pub fn blank(&mut self) -> Result<()> {
        self.card.set_crtc(self.crtc, None, (0, 0), &[], None)?;
        Ok(())
    }
}

impl Drop for BlackScreen {
    fn drop(&mut self) {
        if let Some(fb) = self.fb.take() {
            let _ = self.card.destroy_framebuffer(fb);
        }
        if let Some(db) = self.buffer.take() {
            let _ = self.card.destroy_dumb_buffer(db);
        }
        let _ = drm::Device::release_master_lock(&self.card);
    }
}
