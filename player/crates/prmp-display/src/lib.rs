//! Keeps the HDMI output showing a plain black picture via DRM/KMS.
//!
//! The player becomes DRM master, scans out one black framebuffer on the
//! connected HDMI connector (keeping the current mode if one is set, to avoid
//! a mode switch), and holds it until dropped. This hides the console, cursor
//! and boot messages; on an OLED, black pixels are simply off.
//!
//! Instead of black it can show a picture ([`BlackScreen::show`]): the
//! information pages while no video plays, and photos, which
//! [`BlackScreen::mix`] lets fade into one another.
//!
//! [`BlackScreen`] holds the display; [`output`] only looks (connector,
//! modes, HDR support from the EDID) and needs no DRM master. Only one
//! process can be DRM master: for whoever shows video or web pages (mpv, the
//! browser's compositor), [`BlackScreen::yield_output`] lets go of the
//! display, and [`BlackScreen::take_back`] takes it back afterwards. Needs read and write access to
//! `/dev/dri/card*`; all calls block briefly on the kernel.

#![warn(missing_docs)]

use drm::buffer::DrmFourcc;
use drm::control::{
    ClipRect, Device as ControlDevice, ModeTypeFlags, connector, crtc, dumbbuffer::DumbBuffer, framebuffer,
};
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
    /// The picture in the buffer (`None`: black), to write only what
    /// changes.
    picture: Option<Picture>,
    /// The buffer holds a mixture of this picture and another one.
    mixed: bool,
}

/// A picture to show in place of the black ([`BlackScreen::show`]).
#[derive(Clone)]
pub struct Picture {
    /// Its width in pixels.
    pub width: u32,
    /// Its height in pixels.
    pub height: u32,
    /// Each pixel drawn this many times as wide and as high.
    pub scale: u32,
    /// The pixels, row by row: blue, green, red and a byte without
    /// meaning.
    pub pixels: std::sync::Arc<Vec<u8>>,
}

/// Write a picture, centred, into a mapped buffer of `size` pixels whose
/// rows are `pitch` bytes apart; only the rows that differ from `before`
/// (the same buffer's last picture).
fn copy(buf: &mut [u8], pitch: usize, size: (usize, usize), p: &Picture, before: Option<&Picture>) {
    let k = p.scale.max(1) as usize;
    let (w, h) = (p.width as usize, p.height as usize);
    if w == 0 || p.pixels.len() < w * h * 4 {
        return;
    }
    let same = before.filter(|b| (b.width, b.height, b.scale) == (p.width, p.height, p.scale));
    // What does not fit is cut off; what is left over stays black.
    let (left, top) = (size.0.saturating_sub(w * k) / 2, size.1.saturating_sub(h * k) / 2);
    let across = w.min((size.0 - left) / k);
    let mut line = vec![0u8; across * k * 4];
    for y in 0..h {
        let row = &p.pixels[y * w * 4..][..across * 4];
        if same.is_some_and(|b| &b.pixels[y * w * 4..][..across * 4] == row) {
            continue;
        }
        if k == 1 {
            line.copy_from_slice(row);
        } else {
            for (px, out) in row.as_chunks::<4>().0.iter().zip(line.chunks_exact_mut(4 * k)) {
                for o in out.as_chunks_mut::<4>().0 {
                    *o = *px;
                }
            }
        }
        for j in 0..k {
            let at = (top + y * k + j) * pitch + left * 4;
            if top + y * k + j < size.1
                && let Some(out) = buf.get_mut(at..at + line.len())
            {
                out.copy_from_slice(&line);
            }
        }
    }
}

/// Write a mixture of two pictures of `width` pixels a row into a buffer
/// with rows `pitch` bytes apart: `share` of 256 parts of `to`. By several
/// threads, each with its part of the rows: a 4K picture has 33 MB, and the
/// eye wants thirty of them a second.
fn blend(buf: &mut [u8], pitch: usize, width: usize, from: &Picture, to: &Picture, share: u16) {
    const THREADS: usize = 3;
    let row = width * 4;
    let rows = (buf.len() / pitch).min(from.height as usize);
    let part = rows.div_ceil(THREADS).max(1);
    std::thread::scope(|s| {
        for (i, buf) in buf[..rows * pitch].chunks_mut(part * pitch).enumerate() {
            s.spawn(move || {
                // Mixed in ordinary memory first: the screen's is slow to
                // write in small pieces.
                let mut line = vec![0u8; row];
                for (j, out) in buf.chunks_mut(pitch).enumerate() {
                    let at = (i * part + j) * row;
                    let (a, b) = (&from.pixels[at..at + row], &to.pixels[at..at + row]);
                    for ((o, a), b) in line.iter_mut().zip(a).zip(b) {
                        *o = ((*a as u16 * (256 - share) + *b as u16 * share) >> 8) as u8;
                    }
                    out[..row].copy_from_slice(&line);
                }
            });
        }
    });
}

fn connector_name(info: &connector::Info) -> String {
    format!("{}-{}", info.interface().as_str(), info.interface_id())
}

fn is_hdmi(info: &connector::Info) -> bool {
    matches!(info.interface(), connector::Interface::HDMIA | connector::Interface::HDMIB)
}

/// Whether a connector is the one to use: the one named, of whatever kind
/// (a screen on DisplayPort), else any HDMI one.
fn is_wanted(info: &connector::Info, preferred: Option<&str>) -> bool {
    preferred.map_or_else(|| is_hdmi(info), |p| p == connector_name(info))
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

/// Clear what a video player may have left set on the connector: HDR
/// metadata and a colour space, which would keep the TV in HDR for the
/// black screen and the web pages after an HDR film. A driver without these
/// properties is fine; failures are only logged.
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

/// The names of all connectors (e.g. `HDMI-A-1`, `HDMI-A-2`), with
/// whether a display is connected, on every DRM device: for telling the
/// user which names a setting may take. Needs no DRM master.
pub fn connectors() -> Vec<(String, bool)> {
    let mut all = Vec::new();
    for path in cards().unwrap_or_default() {
        let Ok(f) = OpenOptions::new().read(true).open(&path) else { continue };
        let card = Card(f);
        let Ok(res) = card.resource_handles() else { continue };
        for &h in res.connectors() {
            let Ok(info) = card.get_connector(h, false) else { continue };
            all.push((connector_name(&info), info.state() == connector::State::Connected));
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
            if is_wanted(&info, preferred) && info.state() == connector::State::Connected && !info.modes().is_empty() {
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

/// The mode for text on a TV that shows a small one: 1920×1080 with 50 or
/// 60 pictures a second, else the preferred one, if it is any larger.
fn better_mode(modes: &[Mode]) -> Option<&Mode> {
    let hd = modes.iter().filter(|m| !m.interlaced && (m.width, m.height) == (1920, 1080) && m.refresh < 61.0);
    hd.max_by(|a, b| a.refresh.total_cmp(&b.refresh))
        .or_else(|| modes.iter().find(|m| m.preferred && !m.interlaced && m.width >= 1280))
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
            if is_wanted(&info, preferred) && info.state() == connector::State::Connected && !info.modes().is_empty() {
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
            picture: None,
            mixed: false,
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
            (self.picture, self.mixed) = (None, false);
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

    /// The size of the mode shown, in pixels.
    pub fn size(&self) -> (u32, u32) {
        let (w, h) = self.mode.size();
        (w as u32, h as u32)
    }

    /// Show a picture in place of the black, without a change of mode (so
    /// the TV does not blink). Only the rows that differ from the picture
    /// shown before are written.
    pub fn show(&mut self, picture: Picture) -> Result<()> {
        let (w, h) = self.size();
        let Some(db) = self.buffer.as_mut() else { return Ok(()) };
        let pitch = drm::buffer::Buffer::pitch(db) as usize;
        {
            let mut map = self.card.map_dumb_buffer(db)?;
            let buf = map.as_mut();
            let resized = |b: &Picture| (b.width, b.height, b.scale) != (picture.width, picture.height, picture.scale);
            if self.picture.as_ref().is_some_and(resized) {
                buf.fill(0);
            }
            copy(buf, pitch, (w as usize, h as usize), &picture, self.picture.as_ref().filter(|_| !self.mixed));
        }
        (self.picture, self.mixed) = (Some(picture), false);
        self.dirty();
        Ok(())
    }

    /// Show two pictures at once, `share` of 256 parts of `to` and the rest
    /// of `from`: one step on the way from one to the other, which
    /// [`BlackScreen::show`] ends. Both as large as the screen, pixel for
    /// pixel; anything else is not mixed (the call does nothing).
    pub fn mix(&mut self, from: &Picture, to: &Picture, share: u16) -> Result<()> {
        let (w, h) = self.size();
        let fits = |p: &Picture| (p.width, p.height, p.scale) == (w, h, 1) && p.pixels.len() >= (w * h * 4) as usize;
        let Some(db) = self.buffer.as_mut().filter(|_| fits(from) && fits(to)) else { return Ok(()) };
        let pitch = drm::buffer::Buffer::pitch(db) as usize;
        {
            let mut map = self.card.map_dumb_buffer(db)?;
            blend(map.as_mut(), pitch, w as usize, from, to, share.min(256));
        }
        (self.picture, self.mixed) = (Some(to.clone()), true);
        self.dirty();
        Ok(())
    }

    /// Black again after [`BlackScreen::show`].
    pub fn clear(&mut self) -> Result<()> {
        self.mixed = false;
        if self.picture.take().is_some()
            && let Some(db) = self.buffer.as_mut()
        {
            self.card.map_dumb_buffer(db)?.as_mut().fill(0);
            self.dirty();
        }
        Ok(())
    }

    /// Whether a picture is shown rather than black.
    pub fn shows_picture(&self) -> bool {
        self.picture.is_some()
    }

    /// Tell the driver that the buffer changed. The Pi's scans it out
    /// directly and needs no telling; others keep a copy.
    fn dirty(&self) {
        if let Some(fb) = self.fb {
            // All of it, said in so many words: the kernel refuses an empty
            // list as the library passes it.
            let (w, h) = self.mode.size();
            if let Err(e) = self.card.dirty_framebuffer(fb, &[ClipRect::new(0, 0, w, h)]) {
                tracing::trace!("display: no word to the driver: {e}");
            }
        }
    }

    /// A mode a page of text is readable in: the one shown, if it is at
    /// least 1280 pixels wide, else 1920×1080 (or the TV's preferred
    /// one). `None`: the one shown will do.
    pub fn text_mode(&self) -> Option<String> {
        if self.mode.size().0 >= 1280 {
            return None;
        }
        let info = self.card.get_connector(self.connector, false).ok()?;
        let modes: Vec<Mode> = info.modes().iter().map(Mode::of).collect();
        better_mode(&modes).map(Mode::name).filter(|n| *n != self.mode())
    }

    /// Let another program (mpv) take the output, keeping this black
    /// picture and the device open. Removing the picture on screen made the
    /// kernel switch the output off, and once no program had the device
    /// open it brought its console back (in its own mode): the TV resynced,
    /// two or three times per change of video. Kept, mpv starts in the mode
    /// shown, and shows this picture again when it ends (it restores what
    /// it found).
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

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(width: u32, height: u32, scale: u32, value: u8) -> Picture {
        Picture { width, height, scale, pixels: std::sync::Arc::new(vec![value; (width * height * 4) as usize]) }
    }

    #[test]
    fn pictures_are_scaled_and_centred() {
        // 6 × 4 pixels, rows 32 bytes apart (padding behind them).
        let mut buf = vec![0u8; 32 * 4];
        copy(&mut buf, 32, (6, 4), &picture(2, 1, 2, 7), None);
        let row = |y: usize| buf[y * 32..][..24].to_vec();
        assert_eq!((row(0), row(3)), (vec![0; 24], vec![0; 24]));
        let mut want = vec![0; 4];
        want.extend([7; 16]);
        want.extend([0; 4]);
        assert_eq!((row(1), row(2)), (want.clone(), want));
        assert!(buf[24..32].iter().all(|b| *b == 0), "the padding stays");
    }

    #[test]
    fn only_changed_rows_are_written() {
        let old = picture(3, 3, 1, 1);
        let mut pixels = (*old.pixels).clone();
        pixels[12..24].fill(9);
        let new = Picture { pixels: std::sync::Arc::new(pixels), ..old.clone() };
        // Marked, to see what is written.
        let mut buf = vec![200u8; 12 * 3];
        copy(&mut buf, 12, (3, 3), &new, Some(&old));
        assert_eq!((buf[0], buf[12], buf[24]), (200, 9, 200));
        // Larger than the screen, or too few pixels: no harm.
        copy(&mut buf, 12, (3, 3), &picture(5, 7, 1, 3), None);
        assert!(buf.iter().all(|b| *b == 3));
        let short = Picture { pixels: std::sync::Arc::new(vec![1; 5]), ..old };
        copy(&mut buf, 12, (3, 3), &short, None);
        assert!(buf.iter().all(|b| *b == 3));
    }

    #[test]
    fn pictures_are_mixed() {
        // 5 rows of 2 pixels, 12 bytes apart.
        let (a, b) = (picture(2, 5, 1, 0), picture(2, 5, 1, 200));
        for (share, value) in [(0, 0), (64, 50), (128, 100), (256, 200)] {
            let mut buf = vec![9u8; 12 * 5];
            blend(&mut buf, 12, 2, &a, &b, share);
            for r in buf.chunks(12) {
                assert_eq!((&r[..8], &r[8..]), (&[value; 8][..], &[9; 4][..]));
            }
        }
    }

    #[test]
    fn text_wants_full_hd() {
        let m = |width, height, refresh, preferred, interlaced| Mode { width, height, refresh, preferred, interlaced };
        let all = [
            m(3840, 2160, 60.0, true, false),
            m(1920, 1080, 60.0, false, true),
            m(1920, 1080, 50.0, false, false),
            m(1920, 1080, 120.0, false, false),
            m(1920, 1080, 59.94, false, false),
            m(720, 576, 50.0, false, false),
        ];
        assert_eq!(better_mode(&all).unwrap().name(), "1920x1080@59.94");
        assert_eq!(better_mode(&all[..2]).unwrap().width, 3840);
        assert_eq!(better_mode(&all[5..]), None);
    }
}
