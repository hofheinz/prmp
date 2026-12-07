//! Keeps the HDMI output showing a plain black picture via DRM/KMS.
//!
//! The player becomes DRM master, scans out one black framebuffer on the
//! connected HDMI connector (keeping the current mode if one is set, to avoid
//! a mode switch), and holds it until dropped. This hides the console, cursor
//! and boot messages; on an OLED, black pixels are simply off.

use drm::buffer::DrmFourcc;
use drm::control::{Device as ControlDevice, ModeTypeFlags, connector, crtc, dumbbuffer::DumbBuffer, framebuffer};
use std::fs::{File, OpenOptions};
use std::os::fd::{AsFd, BorrowedFd};
use std::path::{Path, PathBuf};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("no DRM device with a connected HDMI output found")]
    NoOutput,
}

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

impl BlackScreen {
    /// Find a connected HDMI connector (optionally the one named, e.g.
    /// `HDMI-A-1`) on any `/dev/dri/card*` and show black on it.
    pub fn new(preferred: Option<&str>) -> Result<Self> {
        let mut cards: Vec<PathBuf> = std::fs::read_dir("/dev/dri")?
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("card")))
            .collect();
        cards.sort();
        for path in cards {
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

    /// Re-apply the black picture, e.g. after a hotplug event.
    pub fn refresh(&mut self) -> Result<()> {
        self.apply()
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
