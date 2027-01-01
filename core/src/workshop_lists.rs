use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::profiles::write_atomic;
use crate::system::now;
use crate::zb;
use crate::{CoreResult, Error};

pub const FILE: &str = "workshop-lists.json";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedItem {
    pub id: u64,
    pub title: String,
    #[serde(default)]
    pub author: Option<String>,
    #[serde(default)]
    pub preview_view: String,
    #[serde(default)]
    pub collection: bool,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub children: Vec<u64>,
    #[serde(default)]
    pub added_at: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalCollection {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub items: Vec<SavedItem>,
    #[serde(default)]
    pub created_at: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkshopLists {
    #[serde(default)]
    pub favorites: Vec<SavedItem>,
    #[serde(default)]
    pub collections: Vec<LocalCollection>,
}

impl WorkshopLists {
    pub fn is_favorite(&self, id: u64) -> bool {
        self.favorites.iter().any(|x| x.id == id)
    }

    pub fn toggle_favorite(&mut self, mut item: SavedItem) -> bool {
        if let Some(pos) = self.favorites.iter().position(|x| x.id == item.id) {
            self.favorites.remove(pos);
            false
        } else {
            if item.added_at == 0 {
                item.added_at = now();
            }
            self.favorites.insert(0, item);
            true
        }
    }

    pub fn create_collection(&mut self, name: &str) -> Option<&LocalCollection> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return None;
        }
        let stamp = now();
        let id = (1u64..)
            .map(|n| format!("col-{stamp}-{n}"))
            .find(|cand| !self.collections.iter().any(|c| c.id == *cand))
            .expect("unique collection id");
        self.collections.push(LocalCollection {
            id,
            name: trimmed.to_string(),
            items: Vec::new(),
            created_at: stamp,
        });
        self.collections.last()
    }

    pub fn delete_collection(&mut self, id: &str) -> bool {
        let before = self.collections.len();
        self.collections.retain(|c| c.id != id);
        self.collections.len() != before
    }

    pub fn toggle_in_collection(&mut self, col_id: &str, mut item: SavedItem) -> Option<bool> {
        let col = self.collections.iter_mut().find(|c| c.id == col_id)?;
        if let Some(pos) = col.items.iter().position(|x| x.id == item.id) {
            col.items.remove(pos);
            Some(false)
        } else {
            if item.added_at == 0 {
                item.added_at = now();
            }
            col.items.insert(0, item);
            Some(true)
        }
    }

    pub fn in_collection(&self, col_id: &str, item_id: u64) -> bool {
        self.collections
            .iter()
            .find(|c| c.id == col_id)
            .is_some_and(|c| c.items.iter().any(|x| x.id == item_id))
    }
}

pub fn read(path: &Path) -> WorkshopLists {
    fs::read_to_string(path)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

pub fn write(path: &Path, lists: &WorkshopLists) -> CoreResult<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(Error::io(parent))?;
    }
    let text = serde_json::to_string_pretty(lists).map_err(|source| Error::Json {
        path: path.to_path_buf(),
        source,
    })?;
    write_atomic(path, &text)
}

/// Returns `true` if a Workshop item depends on ZombieBuddy (or is ZombieBuddy itself).
/// Because ZombieBuddy is a Workshop dependency rather than a Steam tag, this predicate
/// is evaluated client-side on loaded Workshop results.
pub fn requires_zombiebuddy(id: u64, children: &[u64]) -> bool {
    id == zb::WORKSHOP_STABLE
        || id == zb::WORKSHOP_BETA
        || children
            .iter()
            .any(|c| *c == zb::WORKSHOP_STABLE || *c == zb::WORKSHOP_BETA)
}

pub const BUILD_TAGS: [&str; 3] = ["Build 42", "Build 41", "Build 40"];
pub const MULTIPLAYER_TAG: &str = "Multiplayer";

pub struct TagGroup {
    pub key: &'static str,
    pub tags: &'static [&'static str],
}

/// Curated grouping of official Project Zomboid Steam Workshop topic tags.
pub const TOPIC_GROUPS: &[TagGroup] = &[
    TagGroup {
        key: "world",
        tags: &[
            "Map",
            "Vehicles",
            "Weapons",
            "Clothing/Armor",
            "Items",
            "Building",
            "Farming",
            "Food",
            "Animals",
        ],
    },
    TagGroup {
        key: "mechanics",
        tags: &[
            "QoL",
            "Interface",
            "Skills",
            "Traits",
            "Balance",
            "Realistic",
            "Hardmode",
            "Military",
        ],
    },
    TagGroup {
        key: "content",
        tags: &[
            "Audio",
            "Models",
            "Textures",
            "Framework",
            "Literature",
            "Language/Translation",
            "Pop Culture",
            "Silly/Fun",
            "Misc",
            "WIP",
        ],
    },
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::steamworks::TAGS;

    fn sample(id: u64, title: &str) -> SavedItem {
        SavedItem {
            id,
            title: title.into(),
            author: Some("Author".into()),
            preview_view: String::new(),
            collection: false,
            tags: vec!["Build 42".into(), "Vehicles".into()],
            children: Vec::new(),
            added_at: 100,
        }
    }

    #[test]
    fn topic_groups_cover_all_non_build_non_mp_steam_tags() {
        let grouped: Vec<&str> = TOPIC_GROUPS
            .iter()
            .flat_map(|g| g.tags.iter().copied())
            .collect();
        for tag in TAGS {
            if BUILD_TAGS.contains(&tag) || tag == MULTIPLAYER_TAG {
                continue;
            }
            assert!(
                grouped.contains(&tag),
                "Steam tag {tag:?} missing from TOPIC_GROUPS"
            );
        }
    }

    #[test]
    fn zombiebuddy_dependency_filter_matches_stable_and_beta() {
        assert!(requires_zombiebuddy(3809306528, &[zb::WORKSHOP_STABLE]));
        assert!(requires_zombiebuddy(12345, &[999, zb::WORKSHOP_BETA]));
        assert!(requires_zombiebuddy(zb::WORKSHOP_STABLE, &[]));
        assert!(!requires_zombiebuddy(99999, &[11111, 22222]));
    }

    #[test]
    fn favorites_and_collections_round_trip_atomically() {
        let dir = std::env::temp_dir().join(format!("pzmm_ws_lists_{}", std::process::id()));
        let path = dir.join(FILE);
        let _ = fs::remove_dir_all(&dir);

        let mut lists = WorkshopLists::default();
        assert!(lists.toggle_favorite(sample(10, "Viewpoint")));
        assert!(lists.is_favorite(10));
        assert!(!lists.toggle_favorite(sample(10, "Viewpoint")));
        assert!(!lists.is_favorite(10));
        assert!(lists.toggle_favorite(sample(20, "KI5 Bronco")));

        let col_id = lists.create_collection("Кооп с друзьями").unwrap().id.clone();
        assert_eq!(lists.toggle_in_collection(&col_id, sample(20, "KI5 Bronco")), Some(true));
        assert!(lists.in_collection(&col_id, 20));

        write(&path, &lists).unwrap();
        let loaded = read(&path);
        assert_eq!(loaded, lists);

        assert!(lists.delete_collection(&col_id));
        assert!(lists.collections.is_empty());

        let _ = fs::remove_dir_all(&dir);
    }
}
