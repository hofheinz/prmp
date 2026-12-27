//! The lighting setup prmp keeps itself (in `lights.json` in the state
//! folder): which Zigbee2MQTT groups are rooms, the remotes that belong to
//! a room, saved scenes, the user's atmosphere palettes, the atmosphere
//! running in a room, and routines (with the runs under way). Group
//! membership lives in Zigbee2MQTT alone, so the two can never disagree.

use crate::atmosphere::{self, Atmosphere, Palette};
use crate::routine::{self, Routine};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::io::Write;
use std::path::Path;

/// Scenes per group, at most.
pub const MAX_SCENES: usize = 32;

/// The lighting setup prmp keeps; see the [module documentation](crate::setup).
/// Missing fields take their defaults when read.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Setup {
    /// The file's format ([`SETUP_VERSION`]; absent: 1).
    pub version: u32,
    /// By Zigbee2MQTT group ID.
    pub groups: BTreeMap<u32, GroupMeta>,
    /// The last scene ID given out (IDs are not reused).
    pub next_scene: u32,
    /// Remotes still to be bound to the coordinator instead of their room's
    /// group (done when they next wake up, i.e. at a button press).
    pub rebind: Vec<String>,
    /// The palettes for atmospheres, in order: those prmp comes with
    /// (seeded, with their fixed IDs; changed, renamed or deleted like any
    /// other, and restored by [`Setup::restore_palettes`]), then the user's.
    pub palettes: Vec<Palette>,
    /// Number of the last palette of one's own (`custom-N`).
    pub next_palette: u32,
    /// Routines, in order (at most [`routine::MAX_ROUTINES`]).
    pub routines: Vec<Routine>,
    /// The last routine ID given out (IDs are not reused).
    pub next_routine: u32,
    /// Routines under way (resumed when prmpd starts).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub running: Vec<RoutineRun>,
}

/// A routine under way: its fade, then until its rooms are switched off.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RoutineRun {
    /// The routine's ID.
    pub routine: u32,
    /// When it began (unix milliseconds; a wake-up light's fade start).
    pub start_ms: i64,
    /// When its fade ends (the start for a routine without a fade).
    pub end_ms: i64,
    /// When its rooms are switched off ([`Routine::off_after`]), if.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub off_ms: Option<i64>,
}

/// Format 2 (0.6.10): prmp acts on a remote's buttons itself; remotes are
/// bound to the coordinator, no longer to their room's group.
/// Format 3 (0.6.11): atmospheres (palettes, and the one running per room).
/// Format 4 (0.6.12): the built-in palettes are stored (and so can be
/// changed and deleted); rooms list palettes as shortcuts.
/// Format 5 (0.7.8): an atmosphere's `speed` is a number from 0 to 1
/// ([`atmosphere::Speed`]); the names before (`slow`, `medium`, `fast`)
/// are read as the same tempo.
/// Format 6 (0.8.13): routines (wake-up light, going to sleep, switching at
/// a time or by hand), and the runs under way.
pub const SETUP_VERSION: u32 = 6;

/// What prmp keeps about one Zigbee group.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GroupMeta {
    /// A room: each light is in at most one room.
    pub room: bool,
    /// IEEE addresses of the remotes that control this group.
    pub remotes: Vec<String>,
    /// Saved scenes, at most [`MAX_SCENES`].
    pub scenes: Vec<Scene>,
    /// The atmosphere running in this room (resumed when prmpd starts).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub atmosphere: Option<Atmosphere>,
    /// Palettes (IDs, in order) shown as shortcuts on the rooms overview.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub shortcuts: Vec<String>,
}

/// A saved scene: how each light of a group was.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Scene {
    /// ID, unique within the setup.
    pub id: u32,
    /// Name as given.
    pub name: String,
    /// `set` payload per light, by IEEE address (survives renaming).
    pub states: BTreeMap<String, Value>,
}

impl Setup {
    /// A new setup: no rooms, the built-in palettes.
    pub fn new() -> Setup {
        Setup { version: SETUP_VERSION, palettes: atmosphere::builtin(), ..Setup::default() }
    }

    /// Read `path`; a missing file is a new setup. An older format is
    /// migrated, and references to palettes that are gone dropped (both
    /// written back).
    pub fn load(path: &Path) -> std::io::Result<Setup> {
        let mut s: Setup = match std::fs::read(path) {
            Ok(b) => serde_json::from_slice(&b).map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Setup::new()),
            Err(e) => return Err(e),
        };
        let migrated = s.migrate();
        if s.tidy() || migrated {
            s.save(path)?;
        }
        Ok(s)
    }

    /// Bring an older format up to date; whether anything changed.
    pub fn migrate(&mut self) -> bool {
        if self.version >= SETUP_VERSION {
            return false;
        }
        if self.version < 2 {
            // Remotes were bound to their room's group: bind them to us.
            for m in self.groups.values() {
                for r in &m.remotes {
                    if !self.rebind.contains(r) {
                        self.rebind.push(r.clone());
                    }
                }
            }
        }
        if self.version < 3 {
            // Atmospheres are new: no palettes of one's own, none running.
            self.palettes.clear();
            self.next_palette = 0;
            for m in self.groups.values_mut() {
                m.atmosphere = None;
            }
        }
        if self.version < 4 {
            // The built-in palettes are stored now, ahead of the user's own
            // (`custom-N`, so no ID is taken twice); running atmospheres keep
            // their palette's ID. No shortcuts yet.
            let mut all = atmosphere::builtin();
            let own: Vec<Palette> =
                std::mem::take(&mut self.palettes).into_iter().filter(|p| !all.iter().any(|b| b.id == p.id)).collect();
            all.extend(own);
            self.palettes = all;
            for m in self.groups.values_mut() {
                m.shortcuts.clear();
            }
        }
        // Version 5: the speed names were read as numbers already
        // (`Speed`'s deserializer); the file is written back with them.
        // Version 6: routines are new (none; read as empty).
        self.version = SETUP_VERSION;
        true
    }

    /// Drop running atmospheres and shortcuts whose palette is gone (or
    /// that are not in a room), and switch off routines without a room;
    /// whether anything changed.
    pub fn tidy(&mut self) -> bool {
        let known: Vec<String> = self.palettes.iter().map(|p| p.id.clone()).collect();
        let mut changed = self.rest_routines();
        for m in self.groups.values_mut() {
            if m.atmosphere.as_ref().is_some_and(|a| !m.room || !known.contains(&a.palette)) {
                m.atmosphere = None;
                changed = true;
            }
            let before = m.shortcuts.len();
            m.shortcuts.retain(|p| m.room && known.contains(p));
            changed |= before != m.shortcuts.len();
        }
        changed
    }

    /// Write `path` as a whole: a temporary file, on the disk before it
    /// takes the place of the old one (a power cut leaves one of the two).
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let tmp = path.with_extension("json.tmp");
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(&serde_json::to_vec_pretty(self)?)?;
        f.sync_all()?;
        std::fs::rename(&tmp, path)
    }

    /// What is kept for `group` (the default if nothing).
    pub fn meta(&self, group: u32) -> GroupMeta {
        self.groups.get(&group).cloned().unwrap_or_default()
    }

    /// The entry for `group`, made if missing.
    pub fn meta_mut(&mut self, group: u32) -> &mut GroupMeta {
        self.groups.entry(group).or_default()
    }

    /// Whether `group` is a room.
    pub fn is_room(&self, group: u32) -> bool {
        self.groups.get(&group).is_some_and(|m| m.room)
    }

    /// The group a remote belongs to.
    pub fn remote_group(&self, ieee: &str) -> Option<u32> {
        self.groups.iter().find(|(_, m)| m.remotes.iter().any(|r| r == ieee)).map(|(g, _)| *g)
    }

    /// Put a remote in `group` (or none), out of any other.
    pub fn set_remote_group(&mut self, ieee: &str, group: Option<u32>) {
        for m in self.groups.values_mut() {
            m.remotes.retain(|r| r != ieee);
        }
        if let Some(g) = group {
            self.meta_mut(g).remotes.push(ieee.to_string());
        }
    }

    /// Forget a device (removed from the network).
    pub fn forget_device(&mut self, ieee: &str) {
        self.rebind.retain(|r| r != ieee);
        for m in self.groups.values_mut() {
            m.remotes.retain(|r| r != ieee);
            for s in &mut m.scenes {
                s.states.remove(ieee);
            }
        }
    }

    /// `group` is a room no longer (deleted, or an ordinary group now):
    /// routines lose it, and one left without a room is switched off (it
    /// could not run; the app shows it, to choose another room or delete it).
    pub fn forget_room(&mut self, group: u32) {
        for r in &mut self.routines {
            r.rooms.retain(|g| *g != group);
        }
        self.rest_routines();
    }

    /// Switch off routines without a room; whether there were any.
    fn rest_routines(&mut self) -> bool {
        let mut changed = false;
        for r in self.routines.iter_mut().filter(|r| r.enabled && r.rooms.is_empty()) {
            r.enabled = false;
            changed = true;
        }
        changed
    }

    /// A routine by ID.
    pub fn routine(&self, id: u32) -> Option<&Routine> {
        self.routines.iter().find(|r| r.id == id)
    }

    /// A routine by ID, to change.
    pub fn routine_mut(&mut self, id: u32) -> Option<&mut Routine> {
        self.routines.iter_mut().find(|r| r.id == id)
    }

    /// Add a routine (checked; its rooms must be rooms); its new ID.
    pub fn add_routine(&mut self, mut r: Routine) -> Result<u32, String> {
        if self.routines.len() >= routine::MAX_ROUTINES {
            return Err("too many routines".into());
        }
        r.id = self.next_routine + 1;
        self.check_routine(&mut r)?;
        self.next_routine = r.id;
        let id = r.id;
        self.routines.push(r);
        Ok(id)
    }

    /// Replace a routine (by its ID; checked).
    pub fn update_routine(&mut self, mut r: Routine) -> Result<(), String> {
        self.check_routine(&mut r)?;
        match self.routine_mut(r.id) {
            Some(o) => {
                *o = r;
                Ok(())
            }
            None => Err("no such routine".into()),
        }
    }

    fn check_routine(&self, r: &mut Routine) -> Result<(), String> {
        r.name = r.name.trim().to_string();
        let mut rooms = Vec::new();
        for g in &r.rooms {
            if !self.is_room(*g) {
                return Err(format!("group {g} is not a room"));
            }
            if !rooms.contains(g) {
                rooms.push(*g);
            }
        }
        r.rooms = rooms;
        r.check()?;
        match &r.action {
            routine::Action::Scene { scene } if self.scene(r.rooms[0], *scene).is_none() => {
                Err("no such scene in the room".into())
            }
            routine::Action::Atmosphere { palette } if self.palette(palette).is_none() => {
                Err(format!("no palette {palette}"))
            }
            _ => Ok(()),
        }
    }

    /// Delete a routine (and its run); whether it was there.
    pub fn remove_routine(&mut self, id: u32) -> bool {
        let before = self.routines.len();
        self.routines.retain(|r| r.id != id);
        self.running.retain(|r| r.routine != id);
        before != self.routines.len()
    }

    /// Adds a scene to `group`; its new ID, or an error with [`MAX_SCENES`]
    /// scenes there already.
    pub fn add_scene(&mut self, group: u32, name: &str, states: BTreeMap<String, Value>) -> Result<u32, &'static str> {
        if self.meta(group).scenes.len() >= MAX_SCENES {
            return Err("too many scenes");
        }
        self.next_scene += 1;
        let id = self.next_scene;
        self.meta_mut(group).scenes.push(Scene { id, name: name.to_string(), states });
        Ok(id)
    }

    /// A scene of `group` by ID.
    pub fn scene(&self, group: u32, id: u32) -> Option<&Scene> {
        self.groups.get(&group)?.scenes.iter().find(|s| s.id == id)
    }

    /// A scene of `group` by ID, to change.
    pub fn scene_mut(&mut self, group: u32, id: u32) -> Option<&mut Scene> {
        self.groups.get_mut(&group)?.scenes.iter_mut().find(|s| s.id == id)
    }

    /// Removes a scene; whether it was there.
    pub fn remove_scene(&mut self, group: u32, id: u32) -> bool {
        let Some(m) = self.groups.get_mut(&group) else { return false };
        let before = m.scenes.len();
        m.scenes.retain(|s| s.id != id);
        before != m.scenes.len()
    }

    /// A palette by ID.
    pub fn palette(&self, id: &str) -> Option<Palette> {
        self.palettes.iter().find(|p| p.id == id).cloned()
    }

    /// Add a palette of one's own (checked); its ID.
    pub fn add_palette(&mut self, mut p: Palette) -> Result<String, String> {
        if self.palettes.len() >= atmosphere::MAX_PALETTES {
            return Err("too many palettes".into());
        }
        p.name = p.name.trim().to_string();
        p.check()?;
        self.next_palette += 1;
        p.id = format!("custom-{}", self.next_palette);
        let id = p.id.clone();
        self.palettes.push(p);
        Ok(id)
    }

    /// Change a palette (a built-in one too: [`Setup::restore_palettes`]
    /// brings it back).
    pub fn update_palette(&mut self, mut p: Palette) -> Result<(), String> {
        p.name = p.name.trim().to_string();
        p.check()?;
        match self.palettes.iter_mut().find(|o| o.id == p.id) {
            Some(o) => {
                *o = p;
                Ok(())
            }
            None => Err("no such palette".into()),
        }
    }

    /// Delete a palette (a built-in one too); atmospheres running with it
    /// stop, and it is no longer a shortcut.
    pub fn remove_palette(&mut self, id: &str) -> bool {
        let before = self.palettes.len();
        self.palettes.retain(|p| p.id != id);
        self.tidy();
        before != self.palettes.len()
    }

    /// Bring back the built-in palettes as prmp comes with them (only `id`,
    /// if given): deleted ones return in their place, changed ones are reset.
    /// The user's own stay. Whether anything changed; `Err` for an `id`
    /// that is not a built-in one.
    pub fn restore_palettes(&mut self, id: Option<&str>) -> Result<bool, String> {
        let builtin = atmosphere::builtin();
        if id.is_some_and(|id| !builtin.iter().any(|b| b.id == id)) {
            return Err("not a built-in palette".into());
        }
        let mut changed = false;
        for (k, b) in builtin.iter().enumerate() {
            if id.is_some_and(|id| id != b.id) {
                continue;
            }
            match self.palettes.iter_mut().find(|p| p.id == b.id) {
                Some(p) if p == b => {}
                Some(p) => {
                    *p = b.clone();
                    changed = true;
                }
                None => {
                    // After the built-in ones before it that are there.
                    let at = self
                        .palettes
                        .iter()
                        .rposition(|p| builtin[..k].iter().any(|e| e.id == p.id))
                        .map_or(0, |i| i + 1);
                    self.palettes.insert(at, b.clone());
                    changed = true;
                }
            }
        }
        Ok(changed)
    }

    /// The built-in palette a palette comes from (by its ID), as prmp has it.
    pub fn builtin_palette(id: &str) -> Option<Palette> {
        atmosphere::builtin().into_iter().find(|b| b.id == id)
    }

    /// Set the palettes shown as shortcuts for a room (known IDs, each once).
    pub fn set_shortcuts(&mut self, group: u32, ids: &[String]) -> Result<(), String> {
        if !self.is_room(group) {
            return Err("atmospheres run in rooms".into());
        }
        let mut list: Vec<String> = Vec::new();
        for id in ids {
            if self.palette(id).is_none() {
                return Err(format!("no palette {id}"));
            }
            if !list.contains(id) {
                list.push(id.clone());
            }
        }
        self.meta_mut(group).shortcuts = list;
        Ok(())
    }

    /// The scene after (`step` = 1) or before (−1) `current` in `group`, cyclic.
    pub fn step_scene(&self, group: u32, current: Option<u32>, step: i32) -> Option<u32> {
        let scenes = &self.groups.get(&group)?.scenes;
        if scenes.is_empty() {
            return None;
        }
        let n = scenes.len() as i32;
        let i = match current.and_then(|c| scenes.iter().position(|s| s.id == c)) {
            Some(i) => (i as i32 + step).rem_euclid(n),
            None if step >= 0 => 0,
            None => n - 1,
        };
        Some(scenes[i as usize].id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn version_1_remotes_are_rebound() {
        let dir = std::env::temp_dir().join(format!("prmp-setup-v1-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("lights.json");
        std::fs::write(&p, r#"{"groups":{"3":{"room":true,"remotes":["0x09"],"scenes":[]}},"next_scene":0}"#).unwrap();
        let s = Setup::load(&p).unwrap();
        assert_eq!(s.version, SETUP_VERSION);
        assert_eq!(s.rebind, ["0x09"]);
        assert_eq!(s.remote_group("0x09"), Some(3));
        // Written back: loading again changes nothing.
        let again = Setup::load(&p).unwrap();
        assert_eq!(again, s);
        let _ = std::fs::remove_dir_all(&dir);
        let new = Setup::load(&dir.join("none.json")).unwrap();
        assert_eq!((new.version, new.rebind.len()), (SETUP_VERSION, 0));
        assert_eq!(new.palettes, atmosphere::builtin(), "a new setup has the built-in palettes");
    }

    #[test]
    fn routines_are_kept() {
        let mut s: Setup = serde_json::from_str(
            r#"{"version":5,"groups":{"3":{"room":true,"scenes":[{"id":4,"name":"Evening","states":{}}]},"5":{}}}"#,
        )
        .unwrap();
        assert!(s.migrate());
        assert_eq!((s.version, s.routines.len()), (6, 0));
        s.palettes = atmosphere::builtin();
        let r = |rooms: Vec<u32>, action: routine::Action| Routine {
            id: 0,
            name: " Morning ".into(),
            enabled: true,
            rooms,
            action,
            time: None,
            days: vec![],
            date: None,
            only_if_off: false,
            off_after: None,
            skip: None,
            last: None,
        };
        let id = s.add_routine(r(vec![3, 3], routine::Action::Scene { scene: 4 })).unwrap();
        assert_eq!(
            (id, s.routine(id).unwrap().name.as_str(), s.routine(id).unwrap().rooms.clone()),
            (1, "Morning", vec![3])
        );
        assert!(s.add_routine(r(vec![5], routine::Action::Off)).is_err(), "not a room");
        assert!(s.add_routine(r(vec![3], routine::Action::Scene { scene: 9 })).is_err(), "no such scene");
        assert!(s.add_routine(r(vec![3], routine::Action::Atmosphere { palette: "nope".into() })).is_err());
        let id2 = s.add_routine(r(vec![3], routine::Action::Atmosphere { palette: "ocean".into() })).unwrap();
        assert_eq!(id2, 2, "a refusal takes no ID");
        s.running.push(RoutineRun { routine: id2, start_ms: 1, end_ms: 2, off_ms: None });
        // Stored and read back.
        let again: Setup = serde_json::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
        assert_eq!(again, s);
        // A room that is gone: routines lose it, and one without a room is
        // switched off.
        assert!(s.routine(id).unwrap().enabled);
        s.forget_room(3);
        assert!(s.routine(id).unwrap().rooms.is_empty() && !s.routine(id).unwrap().enabled);
        // The same for a file from before 0.8.57.
        s.routine_mut(id).unwrap().enabled = true;
        assert!(s.tidy() && !s.routine(id).unwrap().enabled);
        assert!(s.remove_routine(id2));
        assert!(s.running.is_empty());
        assert!(!s.remove_routine(id2));
    }

    #[test]
    fn version_2_gets_atmospheres() {
        let mut s: Setup = serde_json::from_str(
            r#"{"version":2,"groups":{"3":{"room":true,"remotes":[],"scenes":[{"id":1,"name":"Evening","states":{}}]}},"next_scene":1,"rebind":[]}"#,
        )
        .unwrap();
        assert!(s.migrate());
        assert_eq!(s.version, SETUP_VERSION);
        assert_eq!(s.palettes, atmosphere::builtin());
        assert!(s.meta(3).atmosphere.is_none());
        assert_eq!(s.meta(3).scenes[0].name, "Evening", "scenes kept");
        assert!(s.rebind.is_empty(), "remotes were bound to prmp already");
        assert!(!s.migrate());
        // Written in the new format, read back the same.
        let again: Setup = serde_json::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
        assert_eq!(again, s);
    }

    #[test]
    fn version_3_gets_the_built_in_palettes() {
        let dir = std::env::temp_dir().join(format!("prmp-setup-v3-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("lights.json");
        std::fs::write(
            &p,
            r##"{"version":3,"groups":{
                "3":{"room":true,"remotes":[],"scenes":[],
                     "atmosphere":{"palette":"ocean","speed":"fast","brightness":100,"depth":0.3}},
                "4":{"room":true,"remotes":[],"scenes":[],
                     "atmosphere":{"palette":"custom-2","speed":"slow","brightness":90,"depth":0.5}},
                "5":{"room":true,"remotes":[],"scenes":[],
                     "atmosphere":{"palette":"custom-7","speed":"slow","brightness":90,"depth":0.5}}},
               "next_scene":0,"rebind":[],
               "palettes":[{"id":"custom-2","name":"Forest","colors":["#00aa00","#005500"],
                            "speed":"slow","brightness":120,"depth":0.3}],
               "next_palette":2}"##,
        )
        .unwrap();
        let s = Setup::load(&p).unwrap();
        assert_eq!(s.version, SETUP_VERSION);
        let ids: Vec<&str> = s.palettes.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids, ["jungle", "desert", "ocean", "sunset", "fire", "aurora", "custom-2"], "built-in ones first");
        assert_eq!(s.palette("ocean").unwrap().name, "Ocean");
        // Running atmospheres stay, but not one whose palette is gone.
        assert_eq!(s.meta(3).atmosphere.unwrap().speed, atmosphere::Speed::fast());
        assert_eq!(s.meta(4).atmosphere.unwrap().palette, "custom-2");
        assert!(s.meta(5).atmosphere.is_none());
        assert_eq!(s.next_palette, 2);
        // Written back: loading again changes nothing.
        assert_eq!(Setup::load(&p).unwrap(), s);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn version_4_speeds_become_numbers() {
        let dir = std::env::temp_dir().join(format!("prmp-setup-v4-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("lights.json");
        std::fs::write(
            &p,
            r##"{"version":4,"groups":{
                "3":{"room":true,"remotes":[],"scenes":[],
                     "atmosphere":{"palette":"ocean","speed":"fast","brightness":100,"depth":0.3}}},
               "next_scene":0,"rebind":[],
               "palettes":[{"id":"ocean","name":"Ocean","colors":["#0b3d91","#00bcd4"],
                            "speed":"slow","brightness":150,"depth":0.6},
                           {"id":"custom-1","name":"Mine","colors":["#00aa00","#005500"],
                            "speed":"medium","brightness":120,"depth":0.3}],
               "next_palette":1}"##,
        )
        .unwrap();
        let s = Setup::load(&p).unwrap();
        assert_eq!(s.version, SETUP_VERSION);
        let period = |sp: atmosphere::Speed| sp.period().as_secs_f64().round();
        assert_eq!(period(s.meta(3).atmosphere.unwrap().speed), 5.0, "fast: every 5 s, as before");
        assert_eq!(period(s.palette("ocean").unwrap().speed), 20.0);
        assert_eq!(period(s.palette("custom-1").unwrap().speed), 10.0);
        // Written back with numbers.
        let text = std::fs::read_to_string(&p).unwrap();
        assert!(
            !text.contains("\"fast\"")
                && !text.contains("\"slow\"")
                && text.contains(&format!("\"version\": {SETUP_VERSION}")),
            "{text}"
        );
        assert_eq!(Setup::load(&p).unwrap(), s);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn built_in_palettes_are_changed_deleted_and_restored() {
        let mut s = Setup::new();
        s.meta_mut(3).room = true;
        let ocean = s.palette("ocean").unwrap();
        s.update_palette(Palette { name: "Sea".into(), speed: atmosphere::Speed::fast(), ..ocean.clone() }).unwrap();
        assert_eq!(s.palette("ocean").unwrap().name, "Sea");
        // Deleting a palette in use stops its atmosphere and drops the shortcut.
        s.set_shortcuts(3, &["fire".into(), "jungle".into(), "fire".into()]).unwrap();
        assert_eq!(s.meta(3).shortcuts, ["fire", "jungle"], "each once, in order");
        s.meta_mut(3).atmosphere =
            Some(Atmosphere { palette: "fire".into(), speed: atmosphere::Speed::fast(), brightness: 100, depth: 0.5 });
        assert!(s.remove_palette("fire") && !s.remove_palette("fire"));
        assert!(s.meta(3).atmosphere.is_none(), "stopped with its palette");
        assert_eq!(s.meta(3).shortcuts, ["jungle"]);
        assert!(s.remove_palette("jungle"));
        assert!(s.meta(3).shortcuts.is_empty());
        let mine = s.add_palette(Palette { id: String::new(), name: "Mine".into(), ..ocean.clone() }).unwrap();
        // One back (in its place), then all: the changed one reset, the user's kept.
        assert!(s.restore_palettes(Some("fire")).unwrap());
        let ids: Vec<&str> = s.palettes.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids, ["desert", "ocean", "sunset", "fire", "aurora", mine.as_str()]);
        assert!(s.restore_palettes(Some(&mine)).is_err(), "not a built-in one");
        assert!(s.restore_palettes(None).unwrap());
        let ids: Vec<&str> = s.palettes.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids, ["jungle", "desert", "ocean", "sunset", "fire", "aurora", mine.as_str()]);
        assert_eq!(s.palette("ocean").unwrap(), ocean);
        assert!(!s.restore_palettes(None).unwrap(), "nothing left to do");
        // Shortcuts: known palettes, rooms only.
        assert!(s.set_shortcuts(3, &["custom-99".into()]).is_err());
        assert!(s.set_shortcuts(4, &["ocean".into()]).is_err());
        s.set_shortcuts(3, &["ocean".into()]).unwrap();
        s.meta_mut(3).room = false;
        assert!(s.tidy() && s.meta(3).shortcuts.is_empty());
    }

    #[test]
    fn palettes_and_atmospheres() {
        let mut s = Setup::new();
        s.meta_mut(3).room = true;
        assert!(s.palette("jungle").is_some(), "built in");
        let mine = Palette {
            id: String::new(),
            name: " Forest ".into(),
            colors: vec!["#00aa00".into(), "#005500".into()],
            speed: atmosphere::Speed::slow(),
            brightness: 120,
            depth: 0.3,
        };
        let id = s.add_palette(mine.clone()).unwrap();
        assert_eq!(s.palette(&id).unwrap().name, "Forest");
        assert_eq!(s.palettes.last().unwrap().id, id);
        assert!(s.add_palette(Palette { colors: vec!["#00aa00".into()], ..mine.clone() }).is_err());
        assert!(s.update_palette(Palette { id: "custom-99".into(), ..mine.clone() }).is_err(), "unknown");
        s.update_palette(Palette { id: id.clone(), name: "Wood".into(), ..mine.clone() }).unwrap();
        assert_eq!(s.palette(&id).unwrap().name, "Wood");
        s.meta_mut(3).atmosphere =
            Some(Atmosphere { palette: id.clone(), speed: atmosphere::Speed::fast(), brightness: 100, depth: 0.5 });
        let json = serde_json::to_string(&s).unwrap();
        let back: Setup = serde_json::from_str(&json).unwrap();
        assert_eq!(back, s);
        assert!(s.remove_palette(&id) && !s.remove_palette(&id));
        assert!(s.meta(3).atmosphere.is_none(), "stopped with its palette");
    }

    #[test]
    fn scenes_remotes_and_file() {
        let mut s = Setup { version: SETUP_VERSION, ..Setup::default() };
        s.meta_mut(3).room = true;
        let a = s.add_scene(3, "Evening", BTreeMap::from([("0x01".into(), json!({"state": "ON"}))])).unwrap();
        let b = s.add_scene(3, "Bright", BTreeMap::new()).unwrap();
        assert_ne!(a, b);
        assert_eq!(s.step_scene(3, None, 1), Some(a));
        assert_eq!(s.step_scene(3, Some(a), 1), Some(b));
        assert_eq!(s.step_scene(3, Some(b), 1), Some(a), "wraps around");
        assert_eq!(s.step_scene(3, Some(a), -1), Some(b));
        assert_eq!(s.step_scene(4, None, 1), None);
        s.set_remote_group("0x09", Some(3));
        s.set_remote_group("0x09", Some(5));
        assert_eq!(s.remote_group("0x09"), Some(5));
        assert!(s.meta(3).remotes.is_empty());
        s.forget_device("0x01");
        assert!(s.scene(3, a).unwrap().states.is_empty());
        assert!(s.remove_scene(3, b) && !s.remove_scene(3, b));

        let dir = std::env::temp_dir().join(format!("prmp-setup-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("lights.json");
        assert_eq!(Setup::load(&f).unwrap(), Setup::new());
        s.save(&f).unwrap();
        assert_eq!(Setup::load(&f).unwrap(), s);
        std::fs::remove_dir_all(&dir).ok();
    }
}
