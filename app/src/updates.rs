use std::path::PathBuf;

use pzmm_core::app_settings::UpdateMode;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Phase {
    #[default]
    None,
    Available,
    Downloading {
        done: u64,
        total: Option<u64>,
    },
    Ready,
    Failed,
}

pub fn on_close_install(
    _mode: UpdateMode,
    _phase: &Phase,
    _game_open: bool,
    _failed_before: bool,
) -> bool {
    false
}

pub fn folder() -> Option<PathBuf> {
    pzmm_core::platform::config_dir().map(|d| d.join("actualizacion"))
}

pub fn installable(_platform_ok: bool, _dev: bool, _game_open: bool) -> Result<(), &'static str> {
    Err("disabled")
}

pub fn after_failed_check(phase: &Phase) -> Phase {
    match phase {
        Phase::Ready | Phase::Downloading { .. } => phase.clone(),
        _ => Phase::Failed,
    }
}

pub fn start_download(_phase: &Phase) -> bool {
    false
}

pub fn why_not(reason: &str) -> String {
    match reason {
        "disabled" => "las actualizaciones automáticas están desactivadas en este fork",
        "game_open" => "cierra el juego para actualizar",
        "dev_build" => "una versión de desarrollo no se actualiza sola",
        _ => "esta copia no se puede actualizar sola: descarga la versión nueva",
    }
    .to_string()
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UpdateStatus {
    pub version: Option<String>,
    #[serde(default)]
    pub phase: Phase,
    pub important: bool,
    pub reason: Option<String>,
    pub failed_install: Option<String>,
}

pub fn platform_ok() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn updates_are_permanently_disabled() {
        assert!(!platform_ok());
        assert!(!start_download(&Phase::Available));
        assert!(!on_close_install(
            UpdateMode::Instalar,
            &Phase::Ready,
            false,
            false
        ));
        assert_eq!(installable(true, false, false), Err("disabled"));
    }
}
