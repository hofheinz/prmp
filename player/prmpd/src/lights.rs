//! Lights: glue between the player and `prmp-lights`.
//!
//! - Following the music (experimental): settings kept in the state
//!   database, cover colours per track.
//! - Managing the Zigbee network (prmp's own coordinator or Zigbee2MQTT): joining, naming and
//!   removing devices, rooms and groups, remotes, manual control, and
//!   scenes saved per room in `lights.json` in the state folder.

use crate::config::LightsConfig;
use crate::state::StateDb;
use prmp_library::{Covers, Library};
use prmp_lights::z2m::{REQUEST_TIMEOUT, restore_payload, valid_name};
use prmp_lights::{
    COORDINATOR, Device, Group, Kind, Lights, MqttConfig, RequestError, Rgb, Settings, Setup, Z2m, ZEvent, palette,
};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tokio::sync::broadcast;

const KEY: &str = "lights";
/// Colours taken from a cover.
const COLOURS: usize = 4;
/// A remote's brightness button: a click's step, and the speed while held
/// (of 254, per second).
const REMOTE_STEP: i32 = 40;
const REMOTE_RATE: i32 = 80;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Stored {
    pub enabled: bool,
    /// Follow the music with this room's lights (then `settings.lights`
    /// and `settings.group` come from the room).
    pub room: Option<u32>,
    #[serde(flatten)]
    pub settings: Settings,
}

#[derive(Debug, thiserror::Error)]
pub enum LightsError {
    #[error("no such {0}")]
    NotFound(&'static str),
    #[error("{0}")]
    Bad(String),
    #[error(transparent)]
    Z2m(#[from] RequestError),
    #[error("cannot save the lighting setup: {0}")]
    Io(String),
}

type Res<T> = Result<T, LightsError>;

fn bad<T>(m: impl Into<String>) -> Res<T> {
    Err(LightsError::Bad(m.into()))
}

pub struct LightsCtl {
    pub lights: Arc<Lights>,
    db: Arc<StateDb>,
    lib: Arc<Library>,
    covers: Covers,
    stored: Mutex<Stored>,
    album: Mutex<Option<String>>,
    setup: Mutex<Setup>,
    setup_path: PathBuf,
    /// Management operations one at a time.
    ops: tokio::sync::Mutex<()>,
    /// The scene a remote last recalled, per group.
    current_scene: Mutex<HashMap<u32, u32>>,
    /// Music settings last given to the effects (after resolving the room).
    applied: Mutex<Option<(Settings, bool)>>,
    events: OnceLock<broadcast::Sender<Value>>,
    /// Debug mode (problems are sent to the app) until then.
    debug_until: Mutex<Option<Instant>>,
}

/// Debug mode ends by itself after this long.
const DEBUG_FOR: Duration = Duration::from_secs(30 * 60);

impl LightsCtl {
    /// `None` when no MQTT broker is configured.
    /// `zigbee`: the stick's device, found before the sandbox closed.
    pub fn new(
        cfg: &LightsConfig,
        zigbee: Option<std::path::PathBuf>,
        db: Arc<StateDb>,
        lib: Arc<Library>,
        state_dir: &std::path::Path,
        cache_dir: &std::path::Path,
    ) -> anyhow::Result<Option<Arc<Self>>> {
        if !cfg.enabled() {
            return Ok(None);
        }
        let stored: Stored = db.get(KEY).unwrap_or_default();
        let setup_path = state_dir.join("lights.json");
        let setup = Setup::load(&setup_path).map_err(|e| anyhow::anyhow!("{}: {e}", setup_path.display()))?;
        let z2m = if cfg.builtin() {
            let Some(device) = zigbee else {
                anyhow::bail!("no Zigbee stick found (zigbee_device = \"{}\")", cfg.zigbee_device);
            };
            tracing::info!("lights: own Zigbee coordinator on {}", device.display());
            Z2m::native(prmp_zigbee::Network::start(prmp_zigbee::Config {
                device,
                channel: cfg.zigbee_channel,
                store: state_dir.join("zigbee.json"),
                log_frames: cfg.zigbee_log_frames,
            }))
        } else {
            Z2m::start(&Self::mqtt_config(cfg)?)
        };
        if cfg.mqtt() {
            tracing::info!("lights: Zigbee2MQTT at {}:{} ({})", cfg.mqtt_host, cfg.mqtt_port, cfg.mqtt_base_topic);
        }
        // Without a room, the stored lights apply as they are; a room's
        // lights are known once the network has told its groups.
        let lights = Lights::start(z2m, stored.settings.clone(), stored.enabled && stored.room.is_none());
        Ok(Some(Arc::new(LightsCtl {
            lights,
            db,
            lib,
            covers: Covers::new(cache_dir.join("covers"))?,
            stored: Mutex::new(stored),
            album: Mutex::new(None),
            setup: Mutex::new(setup),
            setup_path,
            ops: tokio::sync::Mutex::new(()),
            current_scene: Mutex::new(HashMap::new()),
            applied: Mutex::new(None),
            events: OnceLock::new(),
            debug_until: Mutex::new(None),
        })))
    }

    fn mqtt_config(cfg: &LightsConfig) -> anyhow::Result<MqttConfig> {
        let password = match &cfg.mqtt_password_file {
            Some(f) => Some(
                std::fs::read_to_string(f)
                    .map_err(|e| anyhow::anyhow!("lights.mqtt_password_file {}: {e}", f.display()))?
                    .trim()
                    .to_string(),
            ),
            None => None,
        };
        Ok(MqttConfig {
            host: cfg.mqtt_host.clone(),
            port: cfg.mqtt_port,
            base_topic: cfg.mqtt_base_topic.clone(),
            username: (!cfg.mqtt_username.is_empty()).then(|| cfg.mqtt_username.clone()),
            password,
            client_id: "prmpd".into(),
        })
    }

    /// Send events to the player's clients, and act on the network's:
    /// remote buttons, changed devices and groups.
    pub fn attach(self: &Arc<Self>, events: broadcast::Sender<Value>) {
        let _ = self.events.set(events);
        let me = self.clone();
        let mut rx = self.lights.z2m().subscribe();
        tokio::spawn(async move {
            loop {
                let ev = match rx.recv().await {
                    Ok(ev) => ev,
                    Err(broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(_) => break,
                };
                match &ev {
                    ZEvent::Changed => {
                        me.apply_music();
                        me.emit(json!({"type": "lights"}));
                        continue;
                    }
                    ZEvent::Action { ieee, action, group, .. } => me.remote_action(ieee, action, *group),
                    ZEvent::Problem { target, what } => {
                        if me.debug_on() {
                            me.emit(json!({"type": "lights_problem", "target": target, "what": what}));
                        }
                        continue;
                    }
                    _ => {}
                }
                let mut v = serde_json::to_value(&ev).unwrap_or_default();
                v["type"] = "zigbee".into();
                me.emit(v);
            }
        });
    }

    fn emit(&self, v: Value) {
        if let Some(e) = self.events.get() {
            let _ = e.send(v);
        }
    }

    fn save_setup(&self, s: &Setup) -> Res<()> {
        s.save(&self.setup_path).map_err(|e| LightsError::Io(e.to_string()))
    }

    /// Give the effects the music settings, with the room's lights.
    fn apply_music(&self) {
        let st = self.stored();
        let mut settings = st.settings.clone();
        let mut enabled = st.enabled;
        if let Some(room) = st.room {
            match self.lights.z2m().group(room) {
                Some(g) => {
                    let lights: Vec<String> = g
                        .members
                        .iter()
                        .filter(|m| self.lights.z2m().device(m).is_some_and(|d| d.is_light()))
                        .cloned()
                        .collect();
                    settings.group = (lights.len() == g.members.len() && lights.len() > 1).then(|| g.name.clone());
                    settings.lights = lights;
                }
                // Not known yet (or deleted): nothing to drive.
                None => enabled = false,
            }
        }
        let mut applied = self.applied.lock().unwrap();
        if applied.as_ref() != Some(&(settings.clone(), enabled)) {
            self.lights.configure(settings.clone(), enabled);
            *applied = Some((settings, enabled));
        }
    }

    /// A remote's button, for the remote's room: on, off, toggle and
    /// brightness go to the room's group; the arrows step through its
    /// scenes. (IKEA remotes keep a single binding, which is to prmp, so
    /// nothing has to be paired with each light.)
    fn remote_action(self: &Arc<Self>, ieee: &str, action: &str, groupcast: bool) {
        let (room, rebind) = {
            let setup = self.setup.lock().unwrap();
            (setup.remote_group(ieee), setup.rebind.iter().any(|r| r == ieee))
        };
        // Still bound to a group (from before 0.6.10): it is awake now, so
        // bind it to us instead.
        if rebind || groupcast {
            let me = self.clone();
            let ieee = ieee.to_string();
            tokio::spawn(async move {
                let _ = me.rebind_remote(&ieee).await;
            });
        }
        let Some(group) = room else { return };
        let Some(g) = self.lights.z2m().group(group) else { return };
        let step = |d: i32| json!({"brightness_step": d, "transition": 0.3});
        let payload = match action {
            "arrow_right_click" | "arrow_left_click" => {
                let cur = self.current_scene.lock().unwrap().get(&group).copied();
                let next = self.setup.lock().unwrap().step_scene(
                    group,
                    cur,
                    if action == "arrow_right_click" { 1 } else { -1 },
                );
                if let Some(id) = next {
                    if self.send_scene(group, id).is_ok() {
                        tracing::info!("lights: remote {ieee} recalled scene {id} of group {group}");
                    }
                }
                return;
            }
            // The group's lights got these themselves.
            _ if groupcast => return,
            "on" => json!({"state": "ON"}),
            "off" => json!({"state": "OFF"}),
            "toggle" => {
                let z = self.lights.z2m();
                let any_on = g.members.iter().any(|m| z.state(m).is_some_and(|s| s["state"] == "ON"));
                json!({"state": if any_on { "OFF" } else { "ON" }})
            }
            "brightness_up_click" => step(REMOTE_STEP),
            "brightness_down_click" => step(-REMOTE_STEP),
            "brightness_up_hold" => json!({"brightness_move": REMOTE_RATE}),
            "brightness_down_hold" => json!({"brightness_move": -REMOTE_RATE}),
            "brightness_up_release" | "brightness_down_release" => json!({"brightness_move": "stop"}),
            _ => return,
        };
        // Switched off by hand: the music must not switch them on again.
        if payload["state"] == "OFF" {
            let st = self.stored();
            if st.enabled && st.room == Some(group) {
                let _ = self.update(Stored { enabled: false, ..st });
                self.emit(json!({"type": "lights"}));
                tracing::info!("lights: remote {ieee} switched room {group} off; music lights off");
            }
        }
        let z = self.lights.z2m();
        if z.set(&g.name, &payload) {
            tracing::debug!("lights: remote {ieee}: {action} for {}", g.name);
        }
        // Where a move stopped is only known from the lights.
        if payload["brightness_move"] == "stop" {
            let me = self.clone();
            tokio::spawn(async move {
                tokio::time::sleep(Duration::from_millis(500)).await;
                me.lights.z2m().request_state(&g.members);
            });
        }
    }

    /// Bind a remote's buttons to the coordinator (prmp acts on them for
    /// the remote's room), out of its room's group.
    async fn rebind_remote(&self, ieee: &str) -> Res<()> {
        let d = self.device(ieee)?;
        let room = self.setup.lock().unwrap().remote_group(ieee);
        let _op = self.ops.lock().await;
        let groups = self.lights.z2m().groups();
        for g in groups.iter().filter(|g| Some(g.id) == room) {
            let _ = self.req("device/unbind", json!({"from": d.name, "to": g.name})).await;
        }
        let r = self.req("device/bind", json!({"from": d.name, "to": COORDINATOR})).await;
        match &r {
            Ok(_) => {
                let mut setup = self.setup.lock().unwrap().clone();
                if setup.rebind.iter().any(|x| x == ieee) {
                    setup.rebind.retain(|x| x != ieee);
                    self.save_setup(&setup)?;
                    *self.setup.lock().unwrap() = setup;
                }
                tracing::info!("lights: remote {ieee} bound to prmp");
            }
            Err(e) => tracing::info!("lights: binding remote {ieee} to prmp: {e}"),
        }
        r.map(|_| ())
    }

    /// Debug mode: Zigbee problems are sent to the app as they happen.
    pub fn set_debug(&self, on: bool) {
        *self.debug_until.lock().unwrap() = on.then(|| Instant::now() + DEBUG_FOR);
        tracing::info!("lights: debug mode {}", if on { "on" } else { "off" });
    }

    pub fn debug_on(&self) -> bool {
        self.debug_until.lock().unwrap().is_some_and(|u| Instant::now() < u)
    }

    /// What happens to the light commands: the music analysis and what
    /// became of its commands, the running or last test, and (with prmp's
    /// own coordinator) every frame's delivery, per device, with the
    /// recent problems.
    pub fn diagnostics(&self) -> Value {
        let left = self.debug_until.lock().unwrap().map(|u| u.saturating_duration_since(Instant::now()).as_secs());
        let applied = self.applied.lock().unwrap().clone();
        let mut status = self.lights.status();
        let music = status["music"].take();
        let test = status["test"].take();
        json!({
            "debug": self.debug_on(),
            "debug_left_s": left.filter(|l| *l > 0),
            "settings": applied.as_ref().map(|(s, enabled)| json!({
                "enabled": enabled,
                "effect": s.effect,
                "lead_ms": s.lead_ms,
                "lights": s.lights,
                "group": s.group,
            })),
            "status": status,
            "music": music,
            "test": test,
            "zigbee": self.lights.z2m().network().map(|n| n.diagnostics()),
        })
    }

    pub fn reset_diagnostics(&self) {
        self.lights.reset_stats();
        if let Some(n) = self.lights.z2m().network() {
            n.reset_diagnostics();
        }
    }

    /// The lights a test drives (those following the music), or why none.
    pub fn test_ready(&self) -> Res<()> {
        let applied = self.applied.lock().unwrap().clone();
        match applied {
            Some((s, _)) if !s.lights.is_empty() => Ok(()),
            _ => bad("choose the lights for the music (or a room) first"),
        }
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
        *self.stored.lock().unwrap() = s;
        self.apply_music();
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

    /// Everything the app shows: music settings, devices with their state,
    /// groups and rooms with their scenes.
    pub fn json(&self) -> Value {
        let s = self.stored();
        let z = self.lights.z2m();
        let devices = z.devices();
        let groups = z.groups();
        let setup = self.setup.lock().unwrap().clone();
        let room_of = |name: &str| {
            groups.iter().find(|g| setup.is_room(g.id) && g.members.iter().any(|m| m == name)).map(|g| g.id)
        };
        let devs: Vec<Value> = devices
            .iter()
            .map(|d| {
                let mut v = serde_json::to_value(d).unwrap_or_default();
                v["state"] = state_view(z.state(&d.name).as_ref());
                v["room"] = match d.kind {
                    Kind::Remote => setup.remote_group(&d.ieee).into(),
                    _ => room_of(&d.name).into(),
                };
                v
            })
            .collect();
        let name_of = |ieee: &str| devices.iter().find(|d| d.ieee == ieee).map(|d| d.name.clone());
        let grps: Vec<Value> = groups
            .iter()
            .map(|g| {
                let meta = setup.meta(g.id);
                let states: Vec<Value> = g.members.iter().filter_map(|m| z.state(m)).collect();
                let on: Vec<&Value> = states.iter().filter(|st| st["state"] == "ON").collect();
                json!({
                    "id": g.id,
                    "name": g.name,
                    "members": g.members,
                    "room": meta.room,
                    "remotes": meta.remotes.iter().filter_map(|r| name_of(r)).collect::<Vec<_>>(),
                    "scenes": meta.scenes.iter().map(|sc| json!({"id": sc.id, "name": sc.name})).collect::<Vec<_>>(),
                    "state": {
                        "on": !on.is_empty(),
                        "brightness": on.iter().filter_map(|st| st["brightness"].as_u64()).max(),
                    },
                })
            })
            .collect();
        json!({
            "enabled": s.enabled,
            "room": s.room,
            "settings": s.settings,
            "status": self.lights.status(),
            "permit_join": z.permit_join_left(),
            "devices": devs,
            "groups": grps,
        })
    }

    // ---- management (bridge requests in Zigbee2MQTT's terms) ----

    fn device(&self, ieee: &str) -> Res<Device> {
        self.lights.z2m().device(ieee).filter(|d| d.ieee == ieee).ok_or(LightsError::NotFound("device"))
    }

    fn group(&self, id: u32) -> Res<Group> {
        self.lights.z2m().group(id).ok_or(LightsError::NotFound("group"))
    }

    async fn req(&self, what: &str, payload: Value) -> Res<Value> {
        Ok(self.lights.z2m().request(what, payload, REQUEST_TIMEOUT).await?)
    }

    pub async fn permit_join(&self, seconds: u32) -> Res<()> {
        Ok(self.lights.z2m().permit_join(seconds).await?)
    }

    /// Switch, dim or colour a light or group (by name, as in Zigbee2MQTT).
    pub fn control(&self, target: &str, req: &Value) -> Res<()> {
        let z = self.lights.z2m();
        let known = z.devices().iter().any(|d| d.name == target) || z.groups().iter().any(|g| g.name == target);
        if !known {
            return Err(LightsError::NotFound("light or group"));
        }
        let payload = control_payload(req).map_err(LightsError::Bad)?;
        if !z.set(target, &payload) {
            return Err(RequestError::NotConnected.into());
        }
        Ok(())
    }

    /// Rename a device; music settings follow the new name.
    pub async fn rename_device(&self, ieee: &str, to: &str) -> Res<()> {
        let _op = self.ops.lock().await;
        let d = self.device(ieee)?;
        if !valid_name(to) {
            return bad("names need 1 to 64 characters, without / + # and not starting with 0x");
        }
        if d.name == to {
            return Ok(());
        }
        self.req("device/rename", json!({"from": d.name, "to": to, "homeassistant_rename": false})).await?;
        let mut st = self.stored();
        if st.settings.lights.contains(&d.name) {
            for l in &mut st.settings.lights {
                if *l == d.name {
                    *l = to.to_string();
                }
            }
            let _ = self.update(st);
        }
        Ok(())
    }

    /// Remove a device from the network (`force`: also if it does not answer).
    pub async fn remove_device(&self, ieee: &str, force: bool) -> Res<()> {
        let _op = self.ops.lock().await;
        let d = self.device(ieee)?;
        self.req("device/remove", json!({"id": d.ieee, "force": force})).await?;
        let mut setup = self.setup.lock().unwrap().clone();
        setup.forget_device(ieee);
        self.save_setup(&setup)?;
        *self.setup.lock().unwrap() = setup;
        Ok(())
    }

    /// Put a light into a room (out of any other room), or a remote: prmp
    /// then acts on its buttons for the room. `None`: out of all rooms. For
    /// a remote, it is (again) bound to prmp's coordinator, out of any
    /// group; a failed binding is reported in the answer but the
    /// assignment stays (the remote may have been asleep: it is tried
    /// again at its next button press).
    pub async fn set_device_room(self: &Arc<Self>, ieee: &str, room: Option<u32>) -> Res<Value> {
        let _op = self.ops.lock().await;
        let d = self.device(ieee)?;
        if let Some(r) = room {
            self.group(r)?;
        }
        let groups = self.lights.z2m().groups();
        if d.kind == Kind::Remote {
            let old = self.setup.lock().unwrap().remote_group(ieee);
            let mut setup = self.setup.lock().unwrap().clone();
            setup.set_remote_group(ieee, room);
            self.save_setup(&setup)?;
            *self.setup.lock().unwrap() = setup;
            for g in groups.iter().filter(|g| Some(g.id) == old || Some(g.id) == room) {
                let _ = self.req("device/unbind", json!({"from": d.name, "to": g.name})).await;
            }
            let bind = self.req("device/bind", json!({"from": d.name, "to": COORDINATOR})).await.err();
            let mut setup = self.setup.lock().unwrap().clone();
            setup.rebind.retain(|r| r != ieee);
            if bind.is_some() {
                setup.rebind.push(ieee.to_string());
            }
            self.save_setup(&setup)?;
            *self.setup.lock().unwrap() = setup;
            return Ok(json!({"bind_error": bind.map(|e| e.to_string())}));
        }
        let rooms: Vec<&Group> = {
            let setup = self.setup.lock().unwrap();
            groups.iter().filter(|g| setup.is_room(g.id)).collect()
        };
        for g in rooms.iter().filter(|g| Some(g.id) != room && g.members.contains(&d.name)) {
            self.req("group/members/remove", json!({"group": g.name, "device": d.name})).await?;
        }
        if let Some(g) = room.and_then(|r| groups.iter().find(|g| g.id == r)) {
            if !g.members.contains(&d.name) {
                self.req("group/members/add", json!({"group": g.name, "device": d.name})).await?;
            }
        }
        Ok(json!({}))
    }

    /// Bind a remote to prmp again (after it was asleep).
    pub async fn bind_remote(&self, ieee: &str) -> Res<()> {
        self.device(ieee)?;
        if self.setup.lock().unwrap().remote_group(ieee).is_none() {
            return bad("the remote is in no room");
        }
        self.rebind_remote(ieee).await
    }

    /// A new group (`room`: a room). Its ID.
    pub async fn create_group(&self, name: &str, room: bool) -> Res<u32> {
        let _op = self.ops.lock().await;
        if !valid_name(name) {
            return bad("names need 1 to 64 characters, without / + # and not starting with 0x");
        }
        if self.lights.z2m().groups().iter().any(|g| g.name == name) || self.lights.z2m().device(name).is_some() {
            return bad("the name is taken");
        }
        let data = self.req("group/add", json!({"friendly_name": name})).await?;
        let id = data["id"].as_u64().ok_or_else(|| LightsError::Bad("the network gave no group ID".into()))? as u32;
        let mut setup = self.setup.lock().unwrap().clone();
        setup.meta_mut(id).room = room;
        self.save_setup(&setup)?;
        *self.setup.lock().unwrap() = setup;
        self.emit(json!({"type": "lights"}));
        Ok(id)
    }

    /// Rename a group, set its members (device IEEE addresses; lights moved
    /// into a room leave other rooms) or make it a room or not.
    pub async fn update_group(
        &self,
        id: u32,
        name: Option<&str>,
        members: Option<&[String]>,
        room: Option<bool>,
    ) -> Res<()> {
        let _op = self.ops.lock().await;
        let g = self.group(id)?;
        let z = self.lights.z2m();
        if let Some(n) = name.filter(|n| *n != g.name) {
            if !valid_name(n) {
                return bad("names need 1 to 64 characters, without / + # and not starting with 0x");
            }
            self.req("group/rename", json!({"from": g.name, "to": n})).await?;
        }
        let gname = name.unwrap_or(&g.name).to_string();
        if let Some(r) = room {
            let mut setup = self.setup.lock().unwrap().clone();
            setup.meta_mut(id).room = r;
            self.save_setup(&setup)?;
            *self.setup.lock().unwrap() = setup;
        }
        if let Some(members) = members {
            let want: Vec<Device> = members.iter().map(|m| self.device(m)).collect::<Res<_>>()?;
            if want.iter().any(|d| d.kind == Kind::Remote) {
                return bad("remotes are assigned to a room, not made members");
            }
            for d in want.iter().filter(|d| !g.members.contains(&d.name)) {
                if self.setup.lock().unwrap().is_room(id) {
                    let others: Vec<Group> = {
                        let setup = self.setup.lock().unwrap();
                        z.groups().into_iter().filter(|o| o.id != id && setup.is_room(o.id)).collect()
                    };
                    for o in others.iter().filter(|o| o.members.contains(&d.name)) {
                        self.req("group/members/remove", json!({"group": o.name, "device": d.name})).await?;
                    }
                }
                self.req("group/members/add", json!({"group": gname, "device": d.name})).await?;
            }
            for m in g.members.iter().filter(|m| !want.iter().any(|d| d.name == **m)) {
                self.req("group/members/remove", json!({"group": gname, "device": m})).await?;
            }
        }
        self.emit(json!({"type": "lights"}));
        Ok(())
    }

    pub async fn delete_group(&self, id: u32) -> Res<()> {
        let _op = self.ops.lock().await;
        let g = self.group(id)?;
        self.req("group/remove", json!({"id": g.name, "force": false})).await?;
        let mut setup = self.setup.lock().unwrap().clone();
        let remotes = setup.meta(id).remotes;
        setup.groups.remove(&id);
        self.save_setup(&setup)?;
        *self.setup.lock().unwrap() = setup;
        // The room's remotes keep their binding to a group that is gone: drop it.
        for r in remotes {
            if let Some(d) = self.lights.z2m().device(&r) {
                let _ = self.req("device/unbind", json!({"from": d.name, "to": g.name})).await;
            }
        }
        let mut st = self.stored();
        if st.room == Some(id) {
            st.room = None;
            let _ = self.update(st);
        }
        self.emit(json!({"type": "lights"}));
        Ok(())
    }

    // ---- scenes ----

    /// The group's lights as they are now, as `set` payloads by IEEE address.
    fn capture(&self, g: &Group) -> BTreeMap<String, Value> {
        let z = self.lights.z2m();
        g.members
            .iter()
            .filter_map(|m| {
                let d = z.device(m).filter(|d| d.kind == Kind::Light || d.kind == Kind::Switch)?;
                let mut p = restore_payload(&z.state(m)?)?;
                p["transition"] = 1.0.into();
                Some((d.ieee, p))
            })
            .collect()
    }

    /// Save the group's current state as a scene; its ID.
    pub async fn save_scene(&self, group: u32, name: &str) -> Res<u32> {
        let _op = self.ops.lock().await;
        let g = self.group(group)?;
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 64 {
            return bad("scene names need 1 to 64 characters");
        }
        let states = self.capture(&g);
        if states.is_empty() {
            return bad("no light of this group has reported its state yet");
        }
        let mut setup = self.setup.lock().unwrap().clone();
        let id = setup.add_scene(group, name, states).map_err(|e| LightsError::Bad(e.into()))?;
        self.save_setup(&setup)?;
        *self.setup.lock().unwrap() = setup;
        self.emit(json!({"type": "lights"}));
        Ok(id)
    }

    /// Rename a scene, or store the group's current state in it.
    pub async fn update_scene(&self, group: u32, id: u32, name: Option<&str>, recapture: bool) -> Res<()> {
        let _op = self.ops.lock().await;
        let g = self.group(group)?;
        let states = recapture.then(|| self.capture(&g));
        let mut setup = self.setup.lock().unwrap().clone();
        let sc = setup.scene_mut(group, id).ok_or(LightsError::NotFound("scene"))?;
        if let Some(n) = name.map(str::trim) {
            if n.is_empty() || n.chars().count() > 64 {
                return bad("scene names need 1 to 64 characters");
            }
            sc.name = n.to_string();
        }
        if let Some(st) = states.filter(|s| !s.is_empty()) {
            sc.states = st;
        }
        self.save_setup(&setup)?;
        *self.setup.lock().unwrap() = setup;
        self.emit(json!({"type": "lights"}));
        Ok(())
    }

    pub async fn delete_scene(&self, group: u32, id: u32) -> Res<()> {
        let _op = self.ops.lock().await;
        let mut setup = self.setup.lock().unwrap().clone();
        if !setup.remove_scene(group, id) {
            return Err(LightsError::NotFound("scene"));
        }
        self.save_setup(&setup)?;
        *self.setup.lock().unwrap() = setup;
        self.emit(json!({"type": "lights"}));
        Ok(())
    }

    /// Bring the group's lights to a saved scene.
    pub fn recall_scene(&self, group: u32, id: u32) -> Res<()> {
        self.send_scene(group, id)
    }

    fn send_scene(&self, group: u32, id: u32) -> Res<()> {
        let sc = self.setup.lock().unwrap().scene(group, id).cloned().ok_or(LightsError::NotFound("scene"))?;
        let z = self.lights.z2m();
        for (ieee, payload) in &sc.states {
            if let Some(d) = z.device(ieee) {
                z.set(&d.name, payload);
            }
        }
        self.current_scene.lock().unwrap().insert(group, id);
        Ok(())
    }
}

/// A light's state for the app: on/off, brightness, colour (for display).
fn state_view(st: Option<&Value>) -> Value {
    let Some(st) = st else { return Value::Null };
    let rgb = match st["color_mode"].as_str() {
        Some("color_temp") => st["color_temp"].as_f64().map(Rgb::from_mired),
        _ => st["color"]["x"].as_f64().zip(st["color"]["y"].as_f64()).map(|(x, y)| Rgb::from_xy(x, y)),
    }
    .or_else(|| st["color_temp"].as_f64().map(Rgb::from_mired));
    json!({
        "state": st["state"],
        "brightness": st["brightness"],
        "color_temp": st["color_temp"],
        "color_mode": st["color_mode"],
        "rgb": rgb.map(|c| c.hex()),
        "battery": st["battery"],
        "linkquality": st["linkquality"],
    })
}

/// A checked `set` payload from the app's request: `state` (ON, OFF,
/// TOGGLE), `brightness` (0–254), `color` (`{"hex": "#rrggbb"}`),
/// `color_temp` (mired), `transition` (s).
pub fn control_payload(req: &Value) -> Result<Value, String> {
    let Some(o) = req.as_object() else { return Err("expected an object".into()) };
    let mut p = Map::new();
    for (k, v) in o {
        match k.as_str() {
            "state" => {
                let s =
                    v.as_str().map(str::to_ascii_uppercase).filter(|s| matches!(s.as_str(), "ON" | "OFF" | "TOGGLE"));
                p.insert(k.clone(), s.ok_or("state: ON, OFF or TOGGLE")?.into());
            }
            "brightness" => {
                let b = v.as_u64().filter(|b| *b <= 254).ok_or("brightness: 0 to 254")?;
                p.insert(k.clone(), b.into());
            }
            "color_temp" => {
                let t = v.as_u64().filter(|t| (50..=1000).contains(t)).ok_or("color_temp: mired, 50 to 1000")?;
                p.insert(k.clone(), t.into());
            }
            "color" => {
                let c = v["hex"].as_str().and_then(Rgb::parse).ok_or("color: {\"hex\": \"#rrggbb\"}")?;
                p.insert(k.clone(), json!({"hex": c.hex()}));
            }
            "transition" => {
                let t = v.as_f64().filter(|t| (0.0..=30.0).contains(t)).ok_or("transition: 0 to 30 s")?;
                p.insert(k.clone(), t.into());
            }
            _ => return Err(format!("unknown field {k}")),
        }
    }
    if p.is_empty() {
        return Err("nothing to change".into());
    }
    Ok(Value::Object(p))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn control_payloads() {
        assert_eq!(
            control_payload(&json!({"state": "on", "brightness": 100, "color": {"hex": "#FF0080"}})).unwrap(),
            json!({"state": "ON", "brightness": 100, "color": {"hex": "#ff0080"}})
        );
        assert!(control_payload(&json!({"brightness": 300})).is_err());
        assert!(control_payload(&json!({"effect": "blink"})).is_err());
        assert!(control_payload(&json!({})).is_err());
        assert!(control_payload(&json!({"color": {"hex": "red"}})).is_err());
        let v = state_view(Some(
            &json!({"state": "ON", "brightness": 50, "color_mode": "xy", "color": {"x": 0.64, "y": 0.33}}),
        ));
        assert_eq!(v["rgb"].as_str().unwrap()[..3].to_string(), "#ff");
        assert_eq!(state_view(None), Value::Null);
    }
}
