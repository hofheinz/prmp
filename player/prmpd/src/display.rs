//! The black screen, which mpv needs to take over for videos: only one
//! process can be DRM master.

use std::sync::Mutex;

pub struct Display {
    enabled: bool,
    connector: Option<String>,
    screen: Mutex<Option<prmp_display::BlackScreen>>,
}

impl Display {
    pub fn new(enabled: bool, connector: Option<String>) -> Self {
        let d = Display { enabled, connector, screen: Mutex::new(None) };
        d.acquire();
        d
    }

    /// Show black (again), if configured.
    pub fn acquire(&self) {
        if !self.enabled {
            return;
        }
        let mut s = self.screen.lock().unwrap();
        if s.is_none() {
            match prmp_display::BlackScreen::new(self.connector.as_deref()) {
                Ok(b) => *s = Some(b),
                Err(e) => tracing::warn!("black screen unavailable: {e}"),
            }
        }
    }

    /// Give the display up (for mpv).
    pub fn release(&self) {
        drop(self.screen.lock().unwrap().take());
    }

    /// Re-set the mode after the TV came back (HDMI hot-plug).
    pub fn refresh(&self) {
        if let Some(d) = self.screen.lock().unwrap().as_mut() {
            if let Err(e) = d.refresh() {
                tracing::debug!("display refresh: {e}");
            }
        }
    }
}
