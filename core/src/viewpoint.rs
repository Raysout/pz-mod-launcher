use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::profiles::write_atomic;
use crate::zb;
use crate::{CoreResult, Error};

pub const FILE: &str = "viewpoint-catalog.json";
pub const VIEWPOINT_WORKSHOP_ID: u64 = 3809306528;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModStatus {
    Verified,
    Untested,
    Breaks,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogEntry {
    pub id: u64,
    pub title: String,
    #[serde(default)]
    pub role: String,
    pub status: ModStatus,
    #[serde(default)]
    pub note: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogPreset {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub note: String,
    pub ids: Vec<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ViewpointCatalog {
    #[serde(default = "default_version")]
    pub version: u32,
    #[serde(default)]
    pub entries: Vec<CatalogEntry>,
    #[serde(default)]
    pub presets: Vec<CatalogPreset>,
}

fn default_version() -> u32 {
    1
}

impl Default for ViewpointCatalog {
    fn default() -> Self {
        Self {
            version: 1,
            entries: vec![
                CatalogEntry {
                    id: zb::WORKSHOP_STABLE,
                    title: "ZombieBuddy".into(),
                    role: "core".into(),
                    status: ModStatus::Verified,
                    note: "Java patch loader required by every player in Viewpoint multiplayer."
                        .into(),
                },
                CatalogEntry {
                    id: VIEWPOINT_WORKSHOP_ID,
                    title: "Project Viewpoint".into(),
                    role: "core".into(),
                    status: ModStatus::Verified,
                    note: "First/third-person camera overhaul for Build 42 (requires ZombieBuddy)."
                        .into(),
                },
            ],
            presets: vec![CatalogPreset {
                id: "viewpoint-mp-base".into(),
                name: "Viewpoint + Multiplayer Base".into(),
                note: "Verified core pair: ZombieBuddy + Project Viewpoint for Build 42 co-op."
                    .into(),
                ids: vec![zb::WORKSHOP_STABLE, VIEWPOINT_WORKSHOP_ID],
            }],
        }
    }
}

/// Reads the editable Viewpoint + MP catalog JSON, creating the verified default catalog
/// file on first access so the user can customize it directly.
pub fn load_or_create(path: &Path) -> CoreResult<ViewpointCatalog> {
    if path.is_file() {
        let text = fs::read_to_string(path).map_err(Error::io(path))?;
        let cat: ViewpointCatalog =
            serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|source| {
                Error::Json {
                    path: path.to_path_buf(),
                    source,
                }
            })?;
        return Ok(cat);
    }
    let default = ViewpointCatalog::default();
    save(path, &default)?;
    Ok(default)
}

pub fn save(path: &Path, catalog: &ViewpointCatalog) -> CoreResult<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(Error::io(parent))?;
    }
    let text = serde_json::to_string_pretty(catalog).map_err(|source| Error::Json {
        path: path.to_path_buf(),
        source,
    })?;
    write_atomic(path, &text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_catalog_contains_verified_steam_ids() {
        let cat = ViewpointCatalog::default();
        assert!(cat
            .entries
            .iter()
            .any(|e| e.id == VIEWPOINT_WORKSHOP_ID && e.status == ModStatus::Verified));
        assert!(cat
            .entries
            .iter()
            .any(|e| e.id == zb::WORKSHOP_STABLE && e.status == ModStatus::Verified));
        assert_eq!(cat.presets.len(), 1);
        assert_eq!(
            cat.presets[0].ids,
            vec![zb::WORKSHOP_STABLE, VIEWPOINT_WORKSHOP_ID]
        );
    }

    #[test]
    fn load_or_create_persists_and_reloads_custom_entries() {
        let dir = std::env::temp_dir().join(format!("pzmm_vp_cat_{}", std::process::id()));
        let path = dir.join(FILE);
        let _ = fs::remove_dir_all(&dir);

        let mut cat = load_or_create(&path).unwrap();
        assert!(path.is_file());
        cat.entries.push(CatalogEntry {
            id: 123456,
            title: "Test Mod".into(),
            role: "qol".into(),
            status: ModStatus::Untested,
            note: "Check in co-op".into(),
        });
        save(&path, &cat).unwrap();

        let reloaded = load_or_create(&path).unwrap();
        assert_eq!(reloaded, cat);

        let _ = fs::remove_dir_all(&dir);
    }
}
