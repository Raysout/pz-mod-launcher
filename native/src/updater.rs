#![allow(dead_code)]

use pzmm_app::App;
use pzmm_app::updates::{UpdateStatus, why_not};

pub fn status(_app: &App) -> UpdateStatus {
    UpdateStatus::default()
}

pub fn check(app: &App, _manual: bool) -> Result<UpdateStatus, String> {
    Ok(status(app))
}

pub fn install(_app: &App) -> Result<(), String> {
    Err(why_not("disabled"))
}
