//! Lights that follow the music (experimental): glue between the player
//! and `prmp-lights` — configuration, settings kept in the state database,
//! cover colours per track.

use crate::config::LightsConfig;
use crate::state::StateDb;
use prmp_library::{Covers, Library};
use prmp_lights::{Lights, MqttConfig, Settings, palette};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use std::time::Instant;

const KEY: &str = "lights";
/// Colours taken from a cover.
const COLOURS: usize = 4;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Stored {
    pub enabled: bool,
    #[serde(flatten)]
    pub settings: Settings,
}

pub struct LightsCtl {
    pub lights: Arc<Lights>,
    db: Arc<StateDb>,
    lib: Arc<Library>,
    covers: Covers,
    stored: Mutex<Stored>,
    album: Mutex<Option<String>>,
}

impl LightsCtl {
    /// `None` when no MQTT broker is configured.
    pub fn new(
        cfg: &LightsConfig,
        db: Arc<StateDb>,
        lib: Arc<Library>,
        cache_dir: &std::path::Path,
    ) -> anyhow::Result<Option<Arc<Self>>> {
        if !cfg.enabled() {
            return Ok(None);
        }
        let password = match &cfg.password_file {
            Some(f) => Some(
                std::fs::read_to_string(f)
                    .map_err(|e| anyhow::anyhow!("lights.password_file {}: {e}", f.display()))?
                    .trim()
                    .to_string(),
            ),
            None => None,
        };
        let mqtt = MqttConfig {
            host: cfg.mqtt_host.clone(),
            port: cfg.mqtt_port,
            base_topic: cfg.base_topic.clone(),
            username: (!cfg.username.is_empty()).then(|| cfg.username.clone()),
            password,
            client_id: "prmpd".into(),
        };
        let stored: Stored = db.get(KEY).unwrap_or_default();
        let lights = Lights::start(&mqtt, stored.settings.clone(), stored.enabled);
        tracing::info!("lights: Zigbee2MQTT at {}:{} ({})", cfg.mqtt_host, cfg.mqtt_port, cfg.base_topic);
        Ok(Some(Arc::new(LightsCtl {
            lights,
            db,
            lib,
            covers: Covers::new(cache_dir.join("covers"))?,
            stored: Mutex::new(stored),
            album: Mutex::new(None),
        })))
    }

    /// The engine's output tap.
    pub fn tap(&self) -> prmp_audio::TapFn {
        let l = self.lights.clone();
        Arc::new(move |buf: &[f32], ch: usize, at: Instant| l.audio(buf, ch, at))
    }

    pub fn stored(&self) -> Stored {
        self.stored.lock().unwrap().clone()
    }

    pub fn update(&self, s: Stored) -> anyhow::Result<()> {
        let mut s = s;
        s.settings.intensity = s.settings.intensity.clamp(0.0, 1.0);
        s.settings.lead_ms = s.settings.lead_ms.clamp(-500, 1000);
        s.settings.lights.truncate(32);
        self.db.put(KEY, &s)?;
        self.lights.configure(s.settings.clone(), s.enabled);
        *self.stored.lock().unwrap() = s;
        Ok(())
    }

    /// A track is heard from now on: its cover's colours (computed off the
    /// async threads; nothing happens if the album did not change).
    pub fn track_started(self: &Arc<Self>, track_id: i64) {
        let Ok(t) = self.lib.track(track_id) else { return };
        {
            let mut a = self.album.lock().unwrap();
            if a.as_deref() == Some(t.album_id.as_str()) {
                return;
            }
            *a = Some(t.album_id.clone());
        }
        let me = self.clone();
        let heard = Instant::now();
        tokio::task::spawn_blocking(move || {
            let colours = me
                .covers
                .get(&me.lib, &t.album_id, Some(128))
                .ok()
                .map(|img| palette::from_image(&img.data, COLOURS))
                .filter(|p| !p.is_empty())
                .unwrap_or_else(|| vec![palette::WARM]);
            me.lights.track(colours, heard);
        });
    }

    pub fn suspend(&self, on: bool) {
        self.lights.suspend(on);
    }

    pub fn json(&self) -> Value {
        let s = self.stored();
        let z = self.lights.z2m();
        json!({
            "enabled": s.enabled,
            "settings": s.settings,
            "status": self.lights.status(),
            "devices": z.devices(),
            "groups": z.groups(),
        })
    }
}
