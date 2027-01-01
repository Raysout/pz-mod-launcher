use std::collections::{BTreeMap, HashMap};

use serde::{Deserialize, Serialize};

use crate::modinfo::normalize_id;
use crate::zb;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckItem {
    pub code: String,
    pub detail: String,
    pub blocking: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoopCheckReport {
    pub blockers: Vec<CheckItem>,
    pub warnings: Vec<CheckItem>,
    pub changes_summary: Option<String>,
    pub latest_backup_made: Option<u64>,
    pub uses_viewpoint: bool,
    pub needs_zombiebuddy: bool,
    pub zb_installed: Option<String>,
}

impl CoopCheckReport {
    pub fn can_launch(&self) -> bool {
        self.blockers.is_empty()
    }

    pub fn has_warnings(&self) -> bool {
        !self.warnings.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FriendMod {
    pub id: String,
    pub name: String,
    pub workshop_id: Option<u64>,
    pub version: Option<String>,
    pub stamp: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VersionMismatch {
    pub name: String,
    pub mine: String,
    pub theirs: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FriendDiff {
    pub friend_name: String,
    pub only_mine: Vec<String>,
    pub only_theirs: Vec<String>,
    pub order_diffs: Vec<String>,
    pub version_diffs: Vec<VersionMismatch>,
    pub friend_has_versions: bool,
}

impl FriendDiff {
    pub fn is_match(&self) -> bool {
        self.only_mine.is_empty()
            && self.only_theirs.is_empty()
            && self.order_diffs.is_empty()
            && self.version_diffs.is_empty()
    }
}

fn mod_label(m: &FriendMod) -> String {
    if m.name.trim().is_empty() {
        m.id.clone()
    } else {
        m.name.clone()
    }
}

/// Compares enabled mods between our profile and a friend's `.pzprofile` (presence,
/// relative load order, and optional mod version/manifest stamps when present).
pub fn compare_friend(
    friend_name: &str,
    mine: &[FriendMod],
    theirs: &[FriendMod],
) -> FriendDiff {
    let my_map: HashMap<String, &FriendMod> = mine
        .iter()
        .map(|m| (normalize_id(&m.id), m))
        .collect();
    let their_map: HashMap<String, &FriendMod> = theirs
        .iter()
        .map(|m| (normalize_id(&m.id), m))
        .collect();

    let mut only_mine = Vec::new();
    let mut common_mine: Vec<(String, String)> = Vec::new();
    for m in mine {
        let key = normalize_id(&m.id);
        if their_map.contains_key(&key) {
            common_mine.push((key, mod_label(m)));
        } else {
            only_mine.push(mod_label(m));
        }
    }

    let mut only_theirs = Vec::new();
    let mut common_theirs: Vec<String> = Vec::new();
    for t in theirs {
        let key = normalize_id(&t.id);
        if my_map.contains_key(&key) {
            common_theirs.push(key);
        } else {
            only_theirs.push(mod_label(t));
        }
    }

    let their_pos: HashMap<&str, usize> = common_theirs
        .iter()
        .enumerate()
        .map(|(i, k)| (k.as_str(), i))
        .collect();
    let mut order_diffs = Vec::new();
    if common_mine.iter().map(|(k, _)| k.as_str()).ne(common_theirs.iter().map(String::as_str)) {
        for (idx, (key, label)) in common_mine.iter().enumerate() {
            if their_pos.get(key.as_str()).copied() != Some(idx) {
                order_diffs.push(label.clone());
            }
        }
    }

    let friend_has_versions = theirs
        .iter()
        .any(|t| t.version.is_some() || t.stamp.is_some());
    let mut version_diffs = Vec::new();
    for (key, label) in &common_mine {
        let m = my_map[key];
        let t = their_map[key];
        let ver_diff = match (&m.version, &t.version) {
            (Some(a), Some(b)) if a != b => Some((a.clone(), b.clone())),
            _ => None,
        };
        let stamp_diff = match (m.stamp, t.stamp) {
            (Some(a), Some(b)) if a != b => Some((a.to_string(), b.to_string())),
            _ => None,
        };
        if let Some((mine_v, theirs_v)) = ver_diff.or(stamp_diff) {
            version_diffs.push(VersionMismatch {
                name: label.clone(),
                mine: mine_v,
                theirs: theirs_v,
            });
        }
    }

    FriendDiff {
        friend_name: friend_name.to_string(),
        only_mine,
        only_theirs,
        order_diffs,
        version_diffs,
        friend_has_versions,
    }
}

#[derive(Debug, Clone)]
pub struct GuideMod {
    pub name: String,
    pub workshop_id: Option<u64>,
}

/// Generates a copyable setup guide for friends (mod links, `.pzprofile` import steps,
/// and mandatory ZombieBuddy installation steps when Java/Viewpoint mods are enabled).
pub fn friend_guide(
    profile_name: &str,
    game_version: Option<&str>,
    needs_zb: bool,
    uses_viewpoint: bool,
    mods: &[GuideMod],
    lang: &str,
) -> String {
    let mut unique_ws: BTreeMap<u64, String> = BTreeMap::new();
    for m in mods {
        if let Some(id) = m.workshop_id {
            unique_ws.entry(id).or_insert_with(|| m.name.clone());
        }
    }

    let mut out = String::new();
    match lang {
        "ru" => {
            out.push_str(&format!("=== Памятка для игры вместе: {profile_name} ===\n"));
            if let Some(v) = game_version {
                out.push_str(&format!("Версия Project Zomboid: {v}\n"));
            }
            out.push('\n');
            if needs_zb || uses_viewpoint {
                out.push_str("1. ОБЯЗАТЕЛЬНО: Установите ZombieBuddy (нужен КАЖДОМУ игроку");
                if uses_viewpoint {
                    out.push_str(", в сборке есть Project Viewpoint");
                }
                out.push_str("):\n");
                out.push_str(&format!(
                    "   - Подпишитесь на ZombieBuddy: {}\n",
                    zb::steam_workshop_url(zb::WORKSHOP_STABLE)
                ));
                out.push_str("   - Откройте Настройки → ZombieBuddy в PZ Mod Manager и нажмите «Установить» (или установите вручную по инструкции мода).\n");
                out.push_str("   - При первом запуске подтвердите Java-патчи, если появится запрос.\n\n");
                out.push_str("2. Импорт профиля (.pzprofile):\n");
            } else {
                out.push_str("1. Импорт профиля (.pzprofile):\n");
            }
            out.push_str("   - Скачайте отправленный файл .pzprofile.\n");
            out.push_str("   - В PZ Mod Manager нажмите «Импорт профиля» и подпишитесь на недостающие моды.\n\n");
            out.push_str(&format!("Список модов в Workshop ({}):\n", unique_ws.len()));
        }
        "es" => {
            out.push_str(&format!("=== Guía para amigos: {profile_name} ===\n"));
            if let Some(v) = game_version {
                out.push_str(&format!("Versión de Project Zomboid: {v}\n"));
            }
            out.push('\n');
            if needs_zb || uses_viewpoint {
                out.push_str("1. OBLIGATORIO: Instala ZombieBuddy (cada jugador lo necesita");
                if uses_viewpoint {
                    out.push_str(" para Project Viewpoint");
                }
                out.push_str("):\n");
                out.push_str(&format!(
                    "   - Suscríbete a ZombieBuddy: {}\n",
                    zb::steam_workshop_url(zb::WORKSHOP_STABLE)
                ));
                out.push_str("   - Abre Ajustes → ZombieBuddy en PZ Mod Manager y pulsa «Instalar».\n\n");
                out.push_str("2. Importar el perfil (.pzprofile):\n");
            } else {
                out.push_str("1. Importar el perfil (.pzprofile):\n");
            }
            out.push_str("   - Descarga el archivo .pzprofile compartido.\n");
            out.push_str("   - En PZ Mod Manager pulsa «Importar perfil» y suscríbete a los mods que falten.\n\n");
            out.push_str(&format!("Mods del Workshop ({}):\n", unique_ws.len()));
        }
        _ => {
            out.push_str(&format!("=== Co-op setup guide: {profile_name} ===\n"));
            if let Some(v) = game_version {
                out.push_str(&format!("Project Zomboid version: {v}\n"));
            }
            out.push('\n');
            if needs_zb || uses_viewpoint {
                out.push_str("1. REQUIRED: Install ZombieBuddy (EVERY player needs it");
                if uses_viewpoint {
                    out.push_str(" for Project Viewpoint");
                }
                out.push_str("):\n");
                out.push_str(&format!(
                    "   - Subscribe to ZombieBuddy: {}\n",
                    zb::steam_workshop_url(zb::WORKSHOP_STABLE)
                ));
                out.push_str("   - Open Settings → ZombieBuddy in PZ Mod Manager and click “Install”.\n\n");
                out.push_str("2. Import the .pzprofile file:\n");
            } else {
                out.push_str("1. Import the .pzprofile file:\n");
            }
            out.push_str("   - Download the shared .pzprofile file.\n");
            out.push_str("   - In PZ Mod Manager click “Import profile” and subscribe to any missing mods.\n\n");
            out.push_str(&format!("Workshop mods ({}):\n", unique_ws.len()));
        }
    }

    for (id, name) in &unique_ws {
        out.push_str(&format!("- {name}: {}\n", zb::steam_workshop_url(*id)));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fm(id: &str, name: &str, ver: Option<&str>, stamp: Option<u64>) -> FriendMod {
        FriendMod {
            id: id.into(),
            name: name.into(),
            workshop_id: None,
            version: ver.map(str::to_string),
            stamp,
        }
    }

    #[test]
    fn compare_friend_detects_missing_extra_order_and_versions() {
        let mine = vec![
            fm("ZombieBuddy", "ZombieBuddy", Some("2.3.4"), Some(100)),
            fm("Viewpoint", "Project Viewpoint", Some("1.5"), Some(200)),
            fm("CommonSense", "Common Sense", Some("1.0"), Some(300)),
        ];
        let theirs = vec![
            fm("Viewpoint", "Project Viewpoint", Some("1.4"), Some(190)),
            fm("ZombieBuddy", "ZombieBuddy", Some("2.3.4"), Some(100)),
            fm("ExtraMod", "Extra Mod", Some("0.9"), Some(400)),
        ];
        let d = compare_friend("Alex", &mine, &theirs);
        assert!(!d.is_match());
        assert!(d.friend_has_versions);
        assert_eq!(d.only_mine, vec!["Common Sense"]);
        assert_eq!(d.only_theirs, vec!["Extra Mod"]);
        assert_eq!(d.order_diffs, vec!["ZombieBuddy", "Project Viewpoint"]);
        assert_eq!(
            d.version_diffs,
            vec![VersionMismatch {
                name: "Project Viewpoint".into(),
                mine: "1.5".into(),
                theirs: "1.4".into(),
            }]
        );
    }

    #[test]
    fn compare_friend_exact_match_reports_clean() {
        let list = vec![
            fm("ZombieBuddy", "ZombieBuddy", None, None),
            fm("Viewpoint", "Project Viewpoint", None, None),
        ];
        let d = compare_friend("Friend", &list, &list);
        assert!(d.is_match());
        assert!(!d.friend_has_versions);
    }

    #[test]
    fn friend_guide_includes_zombiebuddy_steps_and_links() {
        let text = friend_guide(
            "Кооп B42",
            Some("42.23.0"),
            true,
            true,
            &[
                GuideMod {
                    name: "ZombieBuddy".into(),
                    workshop_id: Some(zb::WORKSHOP_STABLE),
                },
                GuideMod {
                    name: "Project Viewpoint".into(),
                    workshop_id: Some(crate::viewpoint::VIEWPOINT_WORKSHOP_ID),
                },
            ],
            "ru",
        );
        assert!(text.contains("ZombieBuddy"));
        assert!(text.contains("3619862853"));
        assert!(text.contains("3809306528"));
        assert!(text.contains("КАЖДОМУ игроку"));
    }
}
