//! The lighting setup prmp keeps itself (in `lights.json` in the state
//! folder): which Zigbee2MQTT groups are rooms, the remotes that belong to
//! a room, saved scenes, the user's atmosphere palettes and the atmosphere
//! running in a room. Group membership lives in Zigbee2MQTT alone, so the
//! two can never disagree.

use crate::atmosphere::{self, Atmosphere, Palette};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::Path;

/// Scenes per group, and lights per scene, at most.
pub const MAX_SCENES: usize = 32;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Setup {
    /// The file's format ([`SETUP_VERSION`]; absent: 1).
    pub version: u32,
    /// By Zigbee2MQTT group ID.
    pub groups: BTreeMap<u32, GroupMeta>,
    pub next_scene: u32,
    /// Remotes still to be bound to the coordinator instead of their room's
    /// group (done when they next wake up, i.e. at a button press).
    pub rebind: Vec<String>,
    /// The user's palettes for atmospheres (the built-in ones are not stored).
    pub palettes: Vec<Palette>,
    pub next_palette: u32,
}

/// Format 2 (0.6.10): prmp acts on a remote's buttons itself; remotes are
/// bound to the coordinator, no longer to their room's group.
/// Format 3 (0.6.11): atmospheres (palettes, and the one running per room).
pub const SETUP_VERSION: u32 = 3;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GroupMeta {
    /// A room: each light is in at most one room.
    pub room: bool,
    /// IEEE addresses of the remotes that control this group.
    pub remotes: Vec<String>,
    pub scenes: Vec<Scene>,
    /// The atmosphere running in this room (resumed when prmpd starts).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub atmosphere: Option<Atmosphere>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Scene {
    pub id: u32,
    pub name: String,
    /// `set` payload per light, by IEEE address (survives renaming).
    pub states: BTreeMap<String, Value>,
}

impl Setup {
    /// Read `path`; a missing file is an empty setup. An older format is
    /// migrated (and written back).
    pub fn load(path: &Path) -> std::io::Result<Setup> {
        let mut s: Setup = match std::fs::read(path) {
            Ok(b) => serde_json::from_slice(&b).map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Setup { version: SETUP_VERSION, ..Setup::default() });
            }
            Err(e) => return Err(e),
        };
        if s.migrate() {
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
        self.version = SETUP_VERSION;
        true
    }

    /// Write `path` atomically (a temporary file, then rename).
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
        std::fs::rename(&tmp, path)
    }

    pub fn meta(&self, group: u32) -> GroupMeta {
        self.groups.get(&group).cloned().unwrap_or_default()
    }

    pub fn meta_mut(&mut self, group: u32) -> &mut GroupMeta {
        self.groups.entry(group).or_default()
    }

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

    /// Drop what belongs to groups that no longer exist.
    pub fn prune(&mut self, existing: &[u32]) -> bool {
        let before = self.groups.len();
        self.groups.retain(|g, _| existing.contains(g));
        before != self.groups.len()
    }

    pub fn add_scene(&mut self, group: u32, name: &str, states: BTreeMap<String, Value>) -> Result<u32, &'static str> {
        if self.meta(group).scenes.len() >= MAX_SCENES {
            return Err("too many scenes");
        }
        self.next_scene += 1;
        let id = self.next_scene;
        self.meta_mut(group).scenes.push(Scene { id, name: name.to_string(), states });
        Ok(id)
    }

    pub fn scene(&self, group: u32, id: u32) -> Option<&Scene> {
        self.groups.get(&group)?.scenes.iter().find(|s| s.id == id)
    }

    pub fn scene_mut(&mut self, group: u32, id: u32) -> Option<&mut Scene> {
        self.groups.get_mut(&group)?.scenes.iter_mut().find(|s| s.id == id)
    }

    pub fn remove_scene(&mut self, group: u32, id: u32) -> bool {
        let Some(m) = self.groups.get_mut(&group) else { return false };
        let before = m.scenes.len();
        m.scenes.retain(|s| s.id != id);
        before != m.scenes.len()
    }

    /// A palette by ID: built in or the user's.
    pub fn palette(&self, id: &str) -> Option<Palette> {
        atmosphere::builtin().into_iter().chain(self.palettes.iter().cloned()).find(|p| p.id == id)
    }

    /// All palettes: the built-in ones first.
    pub fn all_palettes(&self) -> Vec<Palette> {
        atmosphere::builtin().into_iter().chain(self.palettes.iter().cloned()).collect()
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

    /// Change a palette of one's own (the built-in ones stay as they are).
    pub fn update_palette(&mut self, mut p: Palette) -> Result<(), String> {
        p.name = p.name.trim().to_string();
        p.check()?;
        match self.palettes.iter_mut().find(|o| o.id == p.id) {
            Some(o) => {
                *o = p;
                Ok(())
            }
            None => Err("no such palette of your own".into()),
        }
    }

    /// Delete a palette of one's own; atmospheres running with it stop.
    pub fn remove_palette(&mut self, id: &str) -> bool {
        let before = self.palettes.len();
        self.palettes.retain(|p| p.id != id);
        for m in self.groups.values_mut() {
            if m.atmosphere.as_ref().is_some_and(|a| a.palette == id) {
                m.atmosphere = None;
            }
        }
        before != self.palettes.len()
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
    }

    #[test]
    fn version_2_gets_atmospheres() {
        let mut s: Setup = serde_json::from_str(
            r#"{"version":2,"groups":{"3":{"room":true,"remotes":[],"scenes":[{"id":1,"name":"Evening","states":{}}]}},"next_scene":1,"rebind":[]}"#,
        )
        .unwrap();
        assert!(s.migrate());
        assert_eq!(s.version, SETUP_VERSION);
        assert!(s.palettes.is_empty() && s.meta(3).atmosphere.is_none());
        assert_eq!(s.meta(3).scenes[0].name, "Evening", "scenes kept");
        assert!(s.rebind.is_empty(), "remotes were bound to prmp already");
        assert!(!s.migrate());
        // Written in the new format, read back the same.
        let again: Setup = serde_json::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
        assert_eq!(again, s);
    }

    #[test]
    fn palettes_and_atmospheres() {
        let mut s = Setup { version: SETUP_VERSION, ..Setup::default() };
        s.meta_mut(3).room = true;
        assert!(s.palette("jungle").is_some(), "built in");
        let mine = Palette {
            id: String::new(),
            name: " Forest ".into(),
            colors: vec!["#00aa00".into(), "#005500".into()],
            speed: atmosphere::Speed::Slow,
            brightness: 120,
            depth: 0.3,
        };
        let id = s.add_palette(mine.clone()).unwrap();
        assert_eq!(s.palette(&id).unwrap().name, "Forest");
        assert_eq!(s.all_palettes().last().unwrap().id, id);
        assert!(s.add_palette(Palette { colors: vec!["#00aa00".into()], ..mine.clone() }).is_err());
        assert!(s.update_palette(Palette { id: "jungle".into(), ..mine.clone() }).is_err(), "built-in ones stay");
        s.update_palette(Palette { id: id.clone(), name: "Wood".into(), ..mine.clone() }).unwrap();
        assert_eq!(s.palette(&id).unwrap().name, "Wood");
        s.meta_mut(3).atmosphere =
            Some(Atmosphere { palette: id.clone(), speed: atmosphere::Speed::Fast, brightness: 100, depth: 0.5 });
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
        assert_eq!(Setup::load(&f).unwrap(), Setup { version: SETUP_VERSION, ..Setup::default() });
        s.save(&f).unwrap();
        assert_eq!(Setup::load(&f).unwrap(), s);
        assert!(s.prune(&[3]));
        assert_eq!(s.groups.keys().copied().collect::<Vec<_>>(), [3]);
        std::fs::remove_dir_all(&dir).ok();
    }
}
