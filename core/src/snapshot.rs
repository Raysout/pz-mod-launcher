use std::collections::HashMap;
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::modinfo::normalize_id;
use crate::profiles::write_atomic;
use crate::{CoreResult, Error};

pub const FILE: &str = "last-good-session.json";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SnapshotMod {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub stamp: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionSnapshot {
    pub recorded_at: u64,
    #[serde(default)]
    pub game_version: Option<String>,
    pub mods: Vec<SnapshotMod>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionDiff {
    pub recorded_at: u64,
    pub game_before: Option<String>,
    pub game_now: Option<String>,
    pub added: Vec<String>,
    pub removed: Vec<String>,
    pub updated: Vec<String>,
    pub reordered: bool,
}

impl SessionDiff {
    pub fn game_changed(&self) -> bool {
        self.game_before != self.game_now
            && (self.game_before.is_some() || self.game_now.is_some())
    }

    pub fn is_empty(&self) -> bool {
        !self.game_changed()
            && self.added.is_empty()
            && self.removed.is_empty()
            && self.updated.is_empty()
            && !self.reordered
    }
}

pub fn read(profile_dir: &Path) -> Option<SessionSnapshot> {
    let text = fs::read_to_string(profile_dir.join(FILE)).ok()?;
    serde_json::from_str(&text).ok()
}

pub fn write(profile_dir: &Path, snapshot: &SessionSnapshot) -> CoreResult<()> {
    let path = profile_dir.join(FILE);
    let text = serde_json::to_string_pretty(snapshot).map_err(|source| Error::Json {
        path: path.clone(),
        source,
    })?;
    write_atomic(&path, &text)
}

fn label(m: &SnapshotMod) -> String {
    if m.name.trim().is_empty() {
        m.id.clone()
    } else {
        m.name.clone()
    }
}

fn changed_mod(before: &SnapshotMod, now: &SnapshotMod) -> bool {
    let stamp_diff = match (before.stamp, now.stamp) {
        (Some(a), Some(b)) => a != b,
        _ => false,
    };
    let ver_diff = match (&before.version, &now.version) {
        (Some(a), Some(b)) => a != b,
        _ => false,
    };
    stamp_diff || ver_diff
}

/// Computes differences between the last successful session snapshot and the current profile state.
pub fn diff(before: &SessionSnapshot, now: &SessionSnapshot) -> SessionDiff {
    let before_map: HashMap<String, &SnapshotMod> = before
        .mods
        .iter()
        .map(|m| (normalize_id(&m.id), m))
        .collect();
    let now_map: HashMap<String, &SnapshotMod> = now
        .mods
        .iter()
        .map(|m| (normalize_id(&m.id), m))
        .collect();

    let mut added = Vec::new();
    let mut updated = Vec::new();
    let mut common_now: Vec<String> = Vec::new();

    for m in &now.mods {
        let key = normalize_id(&m.id);
        match before_map.get(&key) {
            None => added.push(label(m)),
            Some(prev) => {
                common_now.push(key);
                if changed_mod(prev, m) {
                    updated.push(label(m));
                }
            }
        }
    }

    let mut removed = Vec::new();
    let mut common_before: Vec<String> = Vec::new();
    for m in &before.mods {
        let key = normalize_id(&m.id);
        if now_map.contains_key(&key) {
            common_before.push(key);
        } else {
            removed.push(label(m));
        }
    }

    let reordered = common_before != common_now;

    SessionDiff {
        recorded_at: before.recorded_at,
        game_before: before.game_version.clone(),
        game_now: now.game_version.clone(),
        added,
        removed,
        updated,
        reordered,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(id: &str, name: &str, ver: Option<&str>, stamp: Option<u64>) -> SnapshotMod {
        SnapshotMod {
            id: id.into(),
            name: name.into(),
            version: ver.map(str::to_string),
            stamp,
        }
    }

    #[test]
    fn identical_snapshots_have_empty_diff() {
        let snap = SessionSnapshot {
            recorded_at: 1000,
            game_version: Some("42.23.0".into()),
            mods: vec![
                m("ModA", "Mod A", Some("1.0"), Some(10)),
                m("ModB", "Mod B", Some("2.0"), Some(20)),
            ],
        };
        let d = diff(&snap, &snap);
        assert!(d.is_empty());
        assert!(!d.game_changed());
    }

    #[test]
    fn detects_added_removed_updated_reordered_and_game_change() {
        let before = SessionSnapshot {
            recorded_at: 1000,
            game_version: Some("42.22.0".into()),
            mods: vec![
                m("ModA", "Alpha", Some("1.0"), Some(100)),
                m("ModB", "Beta", Some("1.2"), Some(200)),
                m("ModC", "Gamma", Some("1.0"), Some(300)),
            ],
        };
        let now = SessionSnapshot {
            recorded_at: 2000,
            game_version: Some("42.23.0".into()),
            mods: vec![
                m("ModC", "Gamma", Some("1.0"), Some(350)), // moved before Alpha + updated stamp
                m("ModA", "Alpha", Some("1.1"), Some(100)), // updated version string
                m("ModD", "Delta", Some("1.0"), Some(400)), // added
            ],
        };
        let d = diff(&before, &now);
        assert!(!d.is_empty());
        assert!(d.game_changed());
        assert_eq!(d.game_before.as_deref(), Some("42.22.0"));
        assert_eq!(d.game_now.as_deref(), Some("42.23.0"));
        assert_eq!(d.added, vec!["Delta"]);
        assert_eq!(d.removed, vec!["Beta"]);
        assert_eq!(d.updated, vec!["Gamma", "Alpha"]);
        assert!(d.reordered);
    }

    #[test]
    fn order_unchanged_when_only_adding_or_removing() {
        let before = SessionSnapshot {
            recorded_at: 1000,
            game_version: Some("42.23.0".into()),
            mods: vec![
                m("ModA", "Alpha", None, Some(1)),
                m("ModB", "Beta", None, Some(2)),
                m("ModC", "Gamma", None, Some(3)),
            ],
        };
        let now = SessionSnapshot {
            recorded_at: 2000,
            game_version: Some("42.23.0".into()),
            mods: vec![
                m("ModA", "Alpha", None, Some(1)),
                m("ModC", "Gamma", None, Some(3)),
                m("ModD", "Delta", None, Some(4)),
            ],
        };
        let d = diff(&before, &now);
        assert_eq!(d.added, vec!["Delta"]);
        assert_eq!(d.removed, vec!["Beta"]);
        assert!(d.updated.is_empty());
        assert!(!d.reordered);
    }

    #[test]
    fn writes_and_reads_snapshot_atomically() {
        let dir = std::env::temp_dir().join(format!("pzmm_snapshot_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let snap = SessionSnapshot {
            recorded_at: 1798100000,
            game_version: Some("42.23.0".into()),
            mods: vec![m("Viewpoint", "Project Viewpoint", Some("1.4"), Some(99))],
        };
        write(&dir, &snap).unwrap();
        assert_eq!(read(&dir), Some(snap));
        let _ = fs::remove_dir_all(&dir);
    }
}
