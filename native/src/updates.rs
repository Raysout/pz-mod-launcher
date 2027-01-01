use std::rc::Rc;

use slint::ComponentHandle;

use crate::state::State;
use crate::{News, Shell};

pub fn refresh(_s: &Rc<State>) {}

pub fn good_session(_s: &State) {}

pub fn show(s: &Rc<State>) {
    let shell = s.ui.global::<Shell>();
    shell.set_update("".into());
    shell.set_update_important(false);
    s.ui.global::<News>().set_kind(0);
}

pub fn connect(_s: &Rc<State>) {}

#[cfg(feature = "demo")]
pub fn pose(_s: &Rc<State>, _what: &str) {}
