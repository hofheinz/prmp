//! Routines (0.8.13): what the lights of some rooms do at a time of day or
//! when started by hand (`prmp_lights::routine`). This part keeps them in
//! `lights.json`, starts them on schedule (local time; checked every
//! [`TICK`]), runs their fades through the lights runtime, switches the
//! rooms off after a while if asked, and stops a run as soon as its lights
//! are changed otherwise (the app, the widget, a remote, a scene or an
//! atmosphere).

use super::{LightsCtl, LightsError, Res, bad};
use prmp_lights::RoutineRun;
use prmp_lights::atmosphere::Atmosphere;
use prmp_lights::routine::{self, Action, Date, FadeKind, FadeLight, FadeRun, Routine, Zone};
use prmp_lights::z2m::restore_payload;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// How often the schedule is looked at.
pub const TICK: Duration = Duration::from_secs(10);
/// A try of a fade lasts this long; the lights are then put back.
const TRY_FADE: Duration = Duration::from_secs(30);
/// A try of a switching routine shows its result this long.
const TRY_SWITCH: Duration = Duration::from_secs(10);

/// A routine under way.
#[derive(Debug, Clone)]
pub(super) struct Active {
    pub routine: u32,
    pub rooms: Vec<u32>,
    /// The fade's start (monotonic; may be in the past).
    pub start: Instant,
    pub start_ms: i64,
    /// When the fade ends (the start for switching).
    pub end_ms: i64,
    /// When the rooms are switched off.
    pub off_ms: Option<i64>,
    /// The fade (none for switching).
    pub fade: Option<FadeKind>,
    /// A try: what the rooms were like, put back after it.
    pub restore: Option<Before>,
}

/// What a try's rooms were like before it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Before {
    /// The lights as `set` payloads, by name (of rooms without an
    /// atmosphere: one that ran takes its lights up again).
    lights: BTreeMap<String, Value>,
    /// Each room's atmosphere, and the scene last recalled there.
    rooms: BTreeMap<u32, (Option<Atmosphere>, Option<u32>)>,
}

impl Active {
    fn stored(&self) -> RoutineRun {
        RoutineRun { routine: self.routine, start_ms: self.start_ms, end_ms: self.end_ms, off_ms: self.off_ms }
    }
}

/// The system's local time (its time zone, with summer time).
pub struct LocalZone;

impl Zone for LocalZone {
    fn unix(&self, date: Date, minute: u32) -> i64 {
        // SAFETY: tm is plain data; mktime only reads and normalizes it.
        unsafe {
            let mut tm: libc::tm = std::mem::zeroed();
            tm.tm_year = date.y - 1900;
            tm.tm_mon = date.m as i32 - 1;
            tm.tm_mday = date.d as i32;
            tm.tm_hour = (minute / 60) as i32;
            tm.tm_min = (minute % 60) as i32;
            tm.tm_isdst = -1;
            libc::mktime(&mut tm) as i64
        }
    }

    fn date(&self, t: i64) -> Date {
        let tt = t as libc::time_t;
        // SAFETY: tt and tm are valid; localtime_r is thread-safe.
        unsafe {
            let mut tm: libc::tm = std::mem::zeroed();
            if libc::localtime_r(&tt, &mut tm).is_null() {
                return routine::Fixed(0).date(t);
            }
            Date { y: tm.tm_year + 1900, m: (tm.tm_mon + 1) as u32, d: tm.tm_mday as u32 }
        }
    }
}

/// Unix milliseconds now.
pub fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

/// Whether the kernel's clock is synchronised (NTP and the like tell it
/// so); `None` if it cannot be asked.
pub fn clock_synced() -> Option<bool> {
    // struct timex is 208 bytes on 64-bit Linux; modes 0 only reads.
    let mut buf = [0u64; 32];
    // SAFETY: the buffer is larger than struct timex and zeroed (modes 0).
    let r = unsafe { libc::syscall(libc::SYS_adjtimex, buf.as_mut_ptr()) };
    // TIME_ERROR (5): the clock is not synchronised.
    (r >= 0).then_some(r != 5)
}

fn yes() -> bool {
    true
}

/// A routine as the app sends it (`POST`/`PUT /lights/routines`).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RoutineReq {
    pub name: String,
    #[serde(default = "yes")]
    pub enabled: bool,
    pub rooms: Vec<u32>,
    pub action: Action,
    pub time: Option<String>,
    #[serde(default)]
    pub days: Vec<u8>,
    pub date: Option<String>,
    #[serde(default)]
    pub only_if_off: bool,
    pub off_after: Option<u32>,
}

impl RoutineReq {
    fn routine(self, id: u32) -> Routine {
        let mut days = self.days;
        days.sort_unstable();
        days.dedup();
        Routine {
            id,
            name: self.name,
            enabled: self.enabled,
            rooms: self.rooms,
            action: self.action,
            time: self.time.filter(|t| !t.is_empty()),
            days,
            date: self.date.filter(|d| !d.is_empty()),
            only_if_off: self.only_if_off,
            off_after: self.off_after,
            skip: None,
            last: None,
        }
    }
}

impl LightsCtl {
    /// Routines for the app, with their next run and the run under way.
    pub fn routines_json(&self) -> Vec<Value> {
        let setup = self.setup.lock().unwrap().clone();
        let runs = self.runs.lock().unwrap().clone();
        let now = now_ms() / 1000;
        setup
            .routines
            .iter()
            .map(|r| {
                let mut v = serde_json::to_value(r).unwrap_or_default();
                if let Some(n) = r.next(&LocalZone, now) {
                    v["next"] = json!({"at": n.at, "start": n.start});
                    if r.skip == Some(n.at) {
                        v["skipped"] = true.into();
                        // The one after the skipped one.
                        let after = Routine { last: Some(n.at), ..r.clone() }.next(&LocalZone, n.start);
                        v["after"] = after.map(|a| json!({"at": a.at, "start": a.start})).into();
                    }
                }
                if let Some(a) = runs.get(&r.id) {
                    let len = (a.end_ms - a.start_ms).max(1) as f64;
                    v["running"] = json!({
                        "start_ms": a.start_ms,
                        "end_ms": a.end_ms,
                        "off_ms": a.off_ms,
                        "try": a.restore.is_some(),
                        "progress": if a.fade.is_some() { ((now_ms() - a.start_ms) as f64 / len).clamp(0.0, 1.0) } else { 1.0 },
                    });
                }
                v
            })
            .collect()
    }

    /// Whether the player's clock is synchronised, as last looked at.
    pub fn clock_json(&self) -> Value {
        json!({"synced": *self.clock.lock().unwrap(), "now": now_ms() / 1000})
    }

    /// Add a routine; its ID.
    pub fn add_routine(&self, req: RoutineReq) -> Res<u32> {
        let id = self.change_setup(|s| s.add_routine(req.routine(0)).map_err(LightsError::Bad))?;
        tracing::info!("lights: routine {id} added");
        self.emit(json!({"type": "lights"}));
        Ok(id)
    }

    /// Change a routine. A skipped run stays skipped while the schedule is
    /// the same.
    pub fn update_routine(&self, id: u32, req: RoutineReq) -> Res<()> {
        let old = self.setup.lock().unwrap().routine(id).cloned().ok_or(LightsError::NotFound("routine"))?;
        let mut r = req.routine(id);
        r.last = old.last;
        if (&r.time, &r.days, &r.date, r.action.fade()) == (&old.time, &old.days, &old.date, old.action.fade()) {
            r.skip = old.skip;
        }
        self.change_setup(|s| s.update_routine(r).map_err(LightsError::Bad))?;
        self.emit(json!({"type": "lights"}));
        Ok(())
    }

    /// Delete a routine (a run under way stops: the lights stay as they are).
    pub fn delete_routine(&self, id: u32) -> Res<()> {
        self.runs.lock().unwrap().remove(&id);
        if !self.change_setup(|s| Ok(s.remove_routine(id)))? {
            return Err(LightsError::NotFound("routine"));
        }
        self.apply_fades();
        self.emit(json!({"type": "lights"}));
        Ok(())
    }

    /// Skip the routine's next run (or not).
    pub fn skip_routine(&self, id: u32, skip: bool) -> Res<()> {
        let r = self.setup.lock().unwrap().routine(id).cloned().ok_or(LightsError::NotFound("routine"))?;
        let next = if skip {
            Some(r.next(&LocalZone, now_ms() / 1000).ok_or_else(|| LightsError::Bad("no run is planned".into()))?.at)
        } else {
            None
        };
        self.change_setup(|s| {
            if let Some(r) = s.routine_mut(id) {
                r.skip = next;
            }
            Ok(())
        })?;
        self.emit(json!({"type": "lights"}));
        Ok(())
    }

    /// Start a routine now (by hand: whether its lights are on does not
    /// matter); `try_it`: a short try (a fade in 30 s), after which the
    /// lights are put back as they were.
    pub fn start_routine(&self, id: u32, try_it: bool) -> Res<()> {
        let r = self.setup.lock().unwrap().routine(id).cloned().ok_or(LightsError::NotFound("routine"))?;
        if r.rooms.is_empty() {
            return bad("the routine has no room");
        }
        let now = now_ms();
        let length = match (r.action.fade(), try_it) {
            (Some(_), true) => TRY_FADE,
            (Some(f), false) => f,
            (None, true) => TRY_SWITCH,
            (None, false) => Duration::ZERO,
        };
        tracing::info!("lights: routine {} ({}) started by hand{}", r.id, r.name, if try_it { ", a try" } else { "" });
        self.begin(&r, now, now + length.as_millis() as i64, try_it)
    }

    /// Stop a routine's run (the lights stay as they are, a try's are put
    /// back); whether one was under way.
    pub fn stop_routine(&self, id: u32) -> bool {
        let Some(a) = self.runs.lock().unwrap().remove(&id) else { return false };
        tracing::info!("lights: routine {id} stopped");
        self.save_runs();
        self.apply_fades();
        if let Some(before) = &a.restore {
            self.put_back(before);
        }
        self.emit(json!({"type": "lights"}));
        true
    }

    /// Begin a run from `start_ms` (may be past: a fade under way) to
    /// `end_ms`.
    fn begin(&self, r: &Routine, start_ms: i64, end_ms: i64, try_it: bool) -> Res<()> {
        let Some(&room) = r.rooms.first() else { return bad("the routine has no room") };
        // One run per room: another routine's there stops.
        self.stop_runs_in(&r.rooms, Some(r.id));
        // Tried again while a try is under way: what was before the first.
        let tried = self.runs.lock().unwrap().remove(&r.id).filter(|a| a.rooms == r.rooms).and_then(|a| a.restore);
        let restore = try_it.then(|| tried.unwrap_or_else(|| self.capture_rooms(&r.rooms)));
        let fade = match &r.action {
            Action::WakeUp { brightness, color_temp, start_brightness, .. } => {
                Some(FadeKind::WakeUp { from: *start_brightness, to: *brightness, mired: *color_temp })
            }
            Action::Sleep { .. } => Some(FadeKind::Sleep),
            _ => None,
        };
        if fade.is_some() {
            for g in &r.rooms {
                self.stop_atmosphere(*g);
            }
        }
        match &r.action {
            Action::Scene { scene } => self.send_scene(room, *scene)?,
            Action::Atmosphere { palette } => {
                for g in &r.rooms {
                    self.start_atmosphere(*g, palette, None, None, None)?;
                }
            }
            Action::Off => self.rooms_off(&r.rooms),
            _ => {}
        }
        let off_ms = r.off_after.filter(|_| !try_it).map(|m| end_ms + m as i64 * 60_000);
        let keep = fade.is_some() || off_ms.is_some() || try_it;
        if keep {
            let ago = Duration::from_millis((now_ms() - start_ms).max(0) as u64);
            let start = Instant::now().checked_sub(ago).unwrap_or_else(Instant::now);
            let a = Active { routine: r.id, rooms: r.rooms.clone(), start, start_ms, end_ms, off_ms, fade, restore };
            self.runs.lock().unwrap().insert(r.id, a);
        }
        self.save_runs();
        self.apply_fades();
        self.emit(json!({"type": "lights"}));
        Ok(())
    }

    /// The rooms as they are now.
    fn capture_rooms(&self, rooms: &[u32]) -> Before {
        let setup = self.setup();
        let scenes = self.current_scene.lock().unwrap().clone();
        let rooms: BTreeMap<u32, _> =
            rooms.iter().map(|g| (*g, (setup.meta(*g).atmosphere, scenes.get(g).copied()))).collect();
        let still: Vec<u32> = rooms.iter().filter(|(_, (a, _))| a.is_none()).map(|(g, _)| *g).collect();
        let z = self.lights.z2m();
        let lights = self
            .room_lights(&still)
            .into_iter()
            .filter_map(|n| {
                let mut p = restore_payload(&z.state(&n)?)?;
                p["transition"] = 1.0.into();
                Some((n, p))
            })
            .collect();
        Before { lights, rooms }
    }

    /// Put the rooms back as they were before a try, an atmosphere that ran
    /// there included.
    fn put_back(&self, before: &Before) {
        let r = self.change_setup(|s| {
            for (g, (atmosphere, _)) in &before.rooms {
                if s.is_room(*g) {
                    s.meta_mut(*g).atmosphere = atmosphere.clone();
                }
            }
            // A palette deleted meanwhile.
            s.tidy();
            Ok(())
        });
        if let Err(e) = r {
            tracing::warn!("lights: {e}");
        }
        {
            let mut scenes = self.current_scene.lock().unwrap();
            for (g, (_, scene)) in &before.rooms {
                match scene {
                    Some(s) => scenes.insert(*g, *s),
                    None => scenes.remove(g),
                };
            }
        }
        self.apply_atmospheres();
        let z = self.lights.z2m();
        for (name, p) in &before.lights {
            z.set(name, p);
        }
    }

    /// The lights of `rooms` (by name), each once.
    fn room_lights(&self, rooms: &[u32]) -> Vec<String> {
        let z = self.lights.z2m();
        let mut out: Vec<String> = Vec::new();
        for g in rooms.iter().filter_map(|g| z.group(*g)) {
            for m in g.members {
                if z.device(&m).is_some_and(|d| d.is_light()) && !out.contains(&m) {
                    out.push(m);
                }
            }
        }
        out
    }

    fn rooms_off(&self, rooms: &[u32]) {
        let z = self.lights.z2m();
        for g in rooms.iter().filter_map(|g| z.group(*g)) {
            self.stop_atmosphere(g.id);
            z.set(&g.name, &json!({"state": "OFF"}));
        }
    }

    /// Keep the runs (not the tries) in `lights.json`, to resume them.
    fn save_runs(&self) {
        let runs: Vec<RoutineRun> =
            self.runs.lock().unwrap().values().filter(|a| a.restore.is_none()).map(Active::stored).collect();
        if self.setup.lock().unwrap().running == runs {
            return;
        }
        if let Err(e) = self.change_setup(|s| {
            s.running = runs;
            Ok(())
        }) {
            tracing::warn!("lights: {e}");
        }
    }

    /// Runs kept in `lights.json` from before a restart, taken up again
    /// (those that are over are dropped at the next tick).
    pub(super) fn resume_runs(&self) {
        let setup = self.setup.lock().unwrap().clone();
        let now = now_ms();
        for run in &setup.running {
            let Some(r) = setup.routine(run.routine) else { continue };
            let ago = Duration::from_millis((now - run.start_ms).max(0) as u64);
            let fade = match &r.action {
                Action::WakeUp { brightness, color_temp, start_brightness, .. } => {
                    Some(FadeKind::WakeUp { from: *start_brightness, to: *brightness, mired: *color_temp })
                }
                Action::Sleep { .. } => Some(FadeKind::Sleep),
                _ => None,
            };
            tracing::info!("lights: routine {} under way since {} s; resumed", r.id, ago.as_secs());
            self.runs.lock().unwrap().insert(
                r.id,
                Active {
                    routine: r.id,
                    rooms: r.rooms.clone(),
                    start: Instant::now().checked_sub(ago).unwrap_or_else(Instant::now),
                    start_ms: run.start_ms,
                    end_ms: run.end_ms,
                    off_ms: run.off_ms,
                    fade,
                    restore: None,
                },
            );
        }
    }

    /// Give the runtime the fades under way, with their rooms' lights
    /// (known once the network has told its groups).
    pub(super) fn apply_fades(&self) {
        let runs = self.runs.lock().unwrap().clone();
        let z = self.lights.z2m();
        let mut fades = BTreeMap::new();
        for a in runs.values() {
            let Some(kind) = a.fade else { continue };
            let lights: Vec<FadeLight> = self
                .room_lights(&a.rooms)
                .into_iter()
                .filter_map(|n| z.device(&n))
                .filter(|d| d.brightness)
                .map(|d| FadeLight {
                    name: d.name.clone(),
                    color: d.color,
                    color_temp: d
                        .color_temp
                        .map(|(lo, hi)| (lo.min(u16::MAX as u32) as u16, hi.min(u16::MAX as u32) as u16)),
                })
                .collect();
            if lights.is_empty() {
                continue;
            }
            let length = Duration::from_millis((a.end_ms - a.start_ms).max(0) as u64);
            fades.insert(a.routine, FadeRun { lights, kind, start: a.start, length });
        }
        let mut applied = self.applied_fades.lock().unwrap();
        if applied.as_ref() != Some(&fades) {
            self.lights.fades(fades.clone());
            *applied = Some(fades);
        }
    }

    /// Lights of `rooms` were changed otherwise: their runs stop (not
    /// `except`'s). A try stops without putting its lights back.
    pub(super) fn stop_runs_in(&self, rooms: &[u32], except: Option<u32>) {
        let stopped: Vec<u32> = {
            let mut runs = self.runs.lock().unwrap();
            let ids: Vec<u32> = runs
                .values()
                .filter(|a| Some(a.routine) != except && a.rooms.iter().any(|g| rooms.contains(g)))
                .map(|a| a.routine)
                .collect();
            for id in &ids {
                runs.remove(id);
            }
            ids
        };
        if stopped.is_empty() {
            return;
        }
        tracing::info!("lights: routines {stopped:?} stopped: their lights were changed");
        self.save_runs();
        self.apply_fades();
        self.emit(json!({"type": "lights"}));
    }

    /// The rooms a light (or group, by name) belongs to.
    pub(super) fn rooms_of(&self, target: &str) -> Vec<u32> {
        let setup = self.setup.lock().unwrap();
        self.lights
            .z2m()
            .groups()
            .iter()
            .filter(|g| setup.is_room(g.id) && (g.name == target || g.members.iter().any(|m| m == target)))
            .map(|g| g.id)
            .collect()
    }

    /// A remote's button in `room`: "on" during a wake-up light brings the
    /// lights to its end at once (true: nothing else to do); any other
    /// button stops the room's run (then handled as always).
    pub(super) fn routine_remote(&self, room: u32, action: &str) -> bool {
        if action.ends_with("_release") {
            return false;
        }
        let run = self.runs.lock().unwrap().values().find(|a| a.rooms.contains(&room)).cloned();
        let Some(a) = run else { return false };
        if action == "on"
            && let Some(FadeKind::WakeUp { to, mired, .. }) = a.fade
            && a.end_ms > now_ms()
        {
            self.runs.lock().unwrap().remove(&a.routine);
            let z = self.lights.z2m();
            for n in self.room_lights(&a.rooms) {
                if let Some(d) = z.device(&n).filter(|d| d.brightness) {
                    let l = FadeLight {
                        name: d.name.clone(),
                        color: d.color,
                        color_temp: d.color_temp.map(|(lo, hi)| (lo as u16, hi as u16)),
                    };
                    z.set(&d.name, &routine::wake_end(&l, to, mired));
                }
            }
            tracing::info!("lights: remote: routine {} brought to its end", a.routine);
            self.save_runs();
            self.apply_fades();
            self.emit(json!({"type": "lights"}));
            return true;
        }
        self.stop_runs_in(&[room], None);
        false
    }

    /// Look at the schedule and the runs under way (every [`TICK`]).
    pub(super) fn routine_tick(&self) {
        *self.clock.lock().unwrap() = clock_synced();
        let now = now_ms();
        let setup = self.setup.lock().unwrap().clone();
        let mut changed = false;
        for r in &setup.routines {
            let Some(o) = r.due(&LocalZone, now / 1000) else {
                // A skip whose run is long past is forgotten.
                if r.skip.is_some_and(|s| s < now / 1000 - 86_400) {
                    let _ = self.change_setup(|s| {
                        if let Some(x) = s.routine_mut(r.id) {
                            x.skip = None;
                        }
                        Ok(())
                    });
                }
                continue;
            };
            // Started (or passed over) once only.
            let skipped = r.skip == Some(o.at);
            let once = r.date.is_some();
            let _ = self.change_setup(|s| {
                if let Some(x) = s.routine_mut(r.id) {
                    x.last = Some(o.at);
                    if skipped {
                        x.skip = None;
                    }
                    if once {
                        x.enabled = false;
                    }
                }
                Ok(())
            });
            changed = true;
            if skipped {
                tracing::info!("lights: routine {} ({}) skipped this time", r.id, r.name);
                continue;
            }
            if r.only_if_off && self.lights.z2m().any_on(&self.room_lights(&r.rooms)) {
                tracing::info!("lights: routine {} ({}) not started: lights are on", r.id, r.name);
                continue;
            }
            tracing::info!("lights: routine {} ({}) starts", r.id, r.name);
            let (start, end) = match r.action.fade() {
                Some(_) => (o.start * 1000, o.end * 1000),
                None => (now, now),
            };
            if let Err(e) = self.begin(r, start, end, false) {
                tracing::warn!("lights: routine {}: {e}", r.id);
            }
        }
        // Runs that are over: a try puts its lights back; then the rooms
        // go off if asked.
        let runs = self.runs.lock().unwrap().clone();
        for a in runs.values() {
            if let Some(before) = &a.restore {
                if now >= a.end_ms + 3000 {
                    self.runs.lock().unwrap().remove(&a.routine);
                    self.put_back(before);
                    changed = true;
                }
                continue;
            }
            match a.off_ms {
                Some(off) if now >= off => {
                    tracing::info!("lights: routine {}: rooms switched off", a.routine);
                    self.runs.lock().unwrap().remove(&a.routine);
                    self.rooms_off(&a.rooms);
                    changed = true;
                }
                Some(_) => {}
                // Ended (a fade, with some time for its last step).
                None if now >= a.end_ms + 5000 => {
                    self.runs.lock().unwrap().remove(&a.routine);
                    changed = true;
                }
                None => {}
            }
        }
        if changed {
            self.save_runs();
            self.apply_fades();
            self.emit(json!({"type": "lights"}));
        }
    }

    /// Look at the schedule every [`TICK`] (from now on).
    pub(super) fn schedule_routines(self: &Arc<Self>) {
        let me = self.clone();
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(TICK);
            tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                tick.tick().await;
                me.routine_tick();
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests() {
        let r: RoutineReq = serde_json::from_value(json!({
            "name": "Morning", "rooms": [3],
            "action": {"kind": "wake_up", "minutes": 20, "brightness": 254, "color_temp": 250},
            "time": "06:45", "days": [5, 1, 1], "only_if_off": true, "off_after": 60,
        }))
        .unwrap();
        let r = r.routine(7);
        assert_eq!((r.id, r.days.clone(), r.enabled), (7, vec![1, 5], true));
        assert!(r.check().is_ok());
        assert!(
            serde_json::from_value::<RoutineReq>(
                json!({"name": "x", "rooms": [], "action": {"kind": "off"}, "skip": 1})
            )
            .is_err(),
            "skip is not set this way"
        );
        // An empty time is none.
        let manual: RoutineReq =
            serde_json::from_value(json!({"name": "x", "rooms": [1], "action": {"kind": "off"}, "time": ""})).unwrap();
        assert!(manual.routine(1).time.is_none());
    }

    #[test]
    fn local_time_round_trips() {
        let z = LocalZone;
        let now = now_ms() / 1000;
        let today = z.date(now);
        let noon = z.unix(today, 12 * 60);
        assert_eq!(z.date(noon), today);
        assert!((noon - now).abs() < 2 * 86_400);
    }
}
