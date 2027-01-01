use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::rc::Rc;
use std::time::Duration;

use pzmm_app::LibraryMod;
use pzmm_core::library_cleanup::{CleanupEntry, aggregate_progress, unused_summary};
use pzmm_core::steamworks::LocalState;
use slint::{ComponentHandle, Image, Timer, TimerMode};

use crate::order::list;
use crate::profile;
use crate::state::{State, attempt, job, open_outside, state};
use crate::{
    LibDetail, Library, LibraryRow, Screen, Shell, WaitingItem, names, shell, steam::STEAM,
    subscribe, texts, when, workshop,
};

const SORTS: [&str; 4] = ["name", "newest", "oldest", "size"];
const KINDS: [&str; 5] = ["", "java", "lua", "map", "vehicle"];
const SOURCES: [&str; 3] = ["", "workshop", "local"];

#[derive(Default)]
struct Shelf {
    mods: Vec<LibraryMod>,
    shown: Vec<usize>,
    chosen: HashSet<String>,
    anchor: Option<usize>,
    waiting: Vec<u64>,
    states: Vec<LocalState>,
    target: Option<String>,
    selected_key: Option<String>,
    posters: HashMap<String, Option<Image>>,
    poll_timer: Option<Timer>,
}

thread_local!(static SHELF: RefCell<Shelf> = RefCell::default());

fn initials(name: &str) -> String {
    let mut out = String::new();
    for word in name.split_whitespace().take(2) {
        if let Some(c) = word.chars().find(|c| c.is_alphanumeric()) {
            for up in c.to_uppercase() {
                out.push(up);
            }
        }
    }
    if out.is_empty() {
        out.push('M');
    }
    out
}

fn load_poster(cache: &mut HashMap<String, Option<Image>>, src: Option<&str>) -> Option<Image> {
    let src = src?.trim();
    if src.is_empty() {
        return None;
    }
    if let Some(cached) = cache.get(src) {
        return cached.clone();
    }
    let img = if src.starts_with("data:") {
        shell::picture(src)
    } else {
        Image::load_from_path(Path::new(src)).ok()
    };
    cache.insert(src.to_string(), img.clone());
    img
}

fn poll_queue(s: &Rc<State>) {
    let ids = SHELF.with_borrow(|x| x.waiting.clone());
    if ids.is_empty() {
        SHELF.with_borrow_mut(|x| {
            x.states.clear();
            x.poll_timer = None;
        });
        let ui = s.ui.global::<Library>();
        ui.set_queue_progress(-1.0);
        ui.set_queue_text("".into());
        return;
    }
    job(
        move |x| x.workshop_states(ids),
        |s, res| {
            if let Ok(states) = res {
                SHELF.with_borrow_mut(|x| x.states = states);
                update_queue_ui(s);
            }
        },
    );
    ensure_poll_timer();
}

fn ensure_poll_timer() {
    SHELF.with_borrow_mut(|x| {
        if x.poll_timer.is_some() || x.waiting.is_empty() {
            return;
        }
        let timer = Timer::default();
        timer.start(TimerMode::Repeated, Duration::from_secs(2), || {
            let Some(s) = state() else { return };
            if s.ui.global::<Shell>().get_screen() != Screen::Library {
                return;
            }
            let ids = SHELF.with_borrow(|x| x.waiting.clone());
            if ids.is_empty() {
                SHELF.with_borrow_mut(|x| x.poll_timer = None);
                return;
            }
            job(
                move |x| x.workshop_states(ids),
                |s, res| {
                    if let Ok(states) = res {
                        SHELF.with_borrow_mut(|x| x.states = states);
                        update_queue_ui(s);
                    }
                },
            );
        });
        x.poll_timer = Some(timer);
    });
}

fn update_queue_ui(s: &State) {
    let ui = s.ui.global::<Library>();
    let l = s.language();
    SHELF.with_borrow(|x| {
        if x.waiting.is_empty() {
            ui.set_queue_progress(-1.0);
            ui.set_queue_text("".into());
            return;
        }
        let q = aggregate_progress(&x.waiting, &x.states);
        if q.total_bytes > 0 {
            let pct = (q.fraction * 100.0).round() as u32;
            let text = s.fill(
                "lib.queue_bytes",
                &[
                    ("done", &q.done_items.to_string()),
                    ("total", &q.total_items.to_string()),
                    ("dl", &texts::size(q.downloaded_bytes, &l)),
                    ("all", &texts::size(q.total_bytes, &l)),
                    ("pct", &pct.to_string()),
                ],
            );
            ui.set_queue_progress(q.fraction);
            ui.set_queue_text(text.into());
        } else if q.done_items > 0 || ui.get_asked() {
            let text = s.fill(
                "lib.queue_items",
                &[
                    ("done", &q.done_items.to_string()),
                    ("total", &q.total_items.to_string()),
                ],
            );
            ui.set_queue_progress(q.fraction);
            ui.set_queue_text(text.into());
        } else {
            ui.set_queue_progress(-1.0);
            ui.set_queue_text("".into());
        }
    });
}

pub fn load(_: &Rc<State>) {
    job(
        |x| (x.library(), x.workshop_waiting().unwrap_or_default()),
        |s, (mods, waiting)| {
            let ui = s.ui.global::<Library>();
            ui.set_reading(false);
            match mods {
                Ok(mut mods) => {
                    mods.sort_by_cached_key(|m| names::key(&m.name));
                    ui.set_error("".into());
                    SHELF.with_borrow_mut(|x| x.mods = mods);
                }
                Err(e) => ui.set_error(texts::error(&e, &s.language()).into()),
            }
            if waiting.is_empty() {
                ui.set_asked(false);
            }
            SHELF.with_borrow_mut(|x| x.waiting = waiting);
            show(s);
            poll_queue(s);
        },
    );
}

fn enter(s: &Rc<State>) {
    let ui = s.ui.global::<Library>();
    let sort = s
        .pref("biblioteca-orden")
        .and_then(|x| SORTS.iter().position(|y| *y == x))
        .unwrap_or(0);
    ui.set_sort(sort as i32);
    let grid = s.pref("biblioteca-vista").as_deref() != Some("tabla");
    ui.set_grid(grid);
    if SHELF.with_borrow(|x| x.mods.is_empty()) {
        ui.set_reading(true);
    }
    SHELF.with_borrow_mut(|x| x.target = s.open.borrow().id.clone());
    follow(s);
    load(s);
}

pub fn follow(s: &Rc<State>) {
    target(s);
    show(s);
}

pub fn target(s: &State) {
    let ui = s.ui.global::<Library>();
    let profiles = s.profiles.borrow();
    let to = SHELF.with_borrow_mut(|x| {
        if !profiles.iter().any(|p| Some(&p.id) == x.target.as_ref()) {
            x.target = s
                .open
                .borrow()
                .id
                .clone()
                .or_else(|| profiles.first().map(|p| p.id.clone()));
        }
        x.target.clone()
    });
    let at = profiles.iter().position(|p| Some(&p.id) == to.as_ref());
    ui.set_targets(list(
        profiles.iter().map(|p| p.name.as_str().into()).collect(),
    ));
    ui.set_target(at.unwrap_or(0) as i32);
    let sections = at.map(|i| profiles[i].sections.clone()).unwrap_or_default();
    let o = s.open.borrow();
    let picked = o
        .view
        .as_ref()
        .filter(|v| Some(&v.id) == to.as_ref())
        .and_then(|v| v.rows.iter().find(|r| Some(&r.id) == o.selection.as_ref()));
    let section = match picked {
        Some(r) => r
            .section
            .as_ref()
            .and_then(|x| sections.iter().position(|y| y == x))
            .map_or(0, |i| i + 1),
        None => sections.len(),
    };
    ui.set_with_sections(!sections.is_empty());
    let mut all = vec![s.t("sections.none").into()];
    all.extend(sections.iter().map(|x| x.as_str().into()));
    ui.set_sections(list(all));
    ui.set_section(section as i32);
}

pub fn show(s: &Rc<State>) {
    let ui = s.ui.global::<Library>();
    let l = s.language();
    let q = ui.get_search().trim().to_lowercase();
    let (kind, source, sort) = (
        KINDS[ui.get_kind() as usize],
        SOURCES[ui.get_source() as usize],
        ui.get_sort(),
    );
    let pending = ui.get_only_pending();
    let only_unused = ui.get_only_unused();
    let inside: HashMap<String, bool> = s
        .view()
        .iter()
        .flat_map(|v| {
            v.rows
                .iter()
                .map(|r| (r.key.clone(), r.enabled))
                .collect::<Vec<_>>()
        })
        .collect();
    SHELF.with_borrow_mut(|x| {
        let summary = unused_summary(x.mods.iter().map(|m| CleanupEntry {
            key: &m.key,
            workshop_id: m.workshop_id,
            bytes: m.bytes,
            used: !m.used_in.is_empty() || inside.contains_key(&m.key),
        }));
        ui.set_unused_btn(if summary.count > 0 {
            if summary.bytes > 0 {
                s.fill(
                    "lib.unused_btn_size",
                    &[
                        ("n", &summary.count.to_string()),
                        ("s", &texts::size(summary.bytes, &l)),
                    ],
                )
                .into()
            } else {
                s.fill("lib.unused_btn_count", &[("n", &summary.count.to_string())])
                    .into()
            }
        } else {
            s.t("lib.unused_mode").into()
        });
        ui.set_unused_banner(if summary.count > 0 {
            s.fill(
                "lib.unused_summary",
                &[
                    ("n", &summary.count.to_string()),
                    ("s", &texts::size(summary.bytes, &l)),
                ],
            )
            .into()
        } else {
            s.t("lib.unused_none").into()
        });

        let has = |t: &str| t.to_lowercase().contains(&q);
        let is_unused = |m: &LibraryMod| m.used_in.is_empty() && !inside.contains_key(&m.key);
        let fits = |m: &LibraryMod| {
            (kind.is_empty() || m.kind == kind)
                && (source.is_empty() || m.source == source)
                && (!pending || m.pending)
                && (!only_unused || is_unused(m))
                && (q.is_empty()
                    || has(&m.name)
                    || m.id.as_deref().is_some_and(has)
                    || m.author.as_deref().is_some_and(has))
        };
        x.shown = (0..x.mods.len()).filter(|i| fits(&x.mods[*i])).collect();
        let mods = &x.mods;
        match sort {
            1 => x
                .shown
                .sort_by_key(|i| (mods[*i].added.is_none(), std::cmp::Reverse(mods[*i].added))),
            2 => x
                .shown
                .sort_by_key(|i| (mods[*i].added.is_none(), mods[*i].added)),
            3 => x.shown.sort_by_key(|i| std::cmp::Reverse(mods[*i].bytes)),
            _ => {}
        }

        let mut rows = Vec::with_capacity(x.shown.len());
        for &i in &x.shown {
            let m = &x.mods[i];
            let img = load_poster(&mut x.posters, m.poster.as_deref());
            rows.push(row(
                s,
                m,
                &inside,
                x.chosen.contains(&m.key),
                img,
                &l,
            ));
        }
        ui.set_rows(list(rows));
        ui.set_count(format!("{} / {}", x.shown.len(), x.mods.len()).into());
        ui.set_total(x.mods.len() as i32);
        let eligible: Vec<&str> = x
            .shown
            .iter()
            .map(|i| &x.mods[*i])
            .filter(|m| m.id.is_some())
            .map(|m| m.key.as_str())
            .collect();
        let on = eligible.iter().filter(|k| x.chosen.contains(**k)).count();
        ui.set_all(if on == 0 {
            0
        } else {
            1 + i32::from(on < eligible.len())
        });
        ui.set_chosen(x.chosen.len() as i32);
        ui.set_chosen_text(s.count("batch.n", x.chosen.len()).into());
        ui.set_add_text(
            if x.chosen.is_empty() {
                s.t("lib.add_nothing")
            } else {
                s.count("lib.add_enable", x.chosen.len())
            }
            .into(),
        );
        ui.set_remove_chosen_text(s.count("lib.remove_chosen", x.chosen.len()).into());
        let chosen_local = x
            .mods
            .iter()
            .filter(|m| x.chosen.contains(&m.key) && m.workshop_id.is_none())
            .count();
        let chosen_ws = x.chosen.len().saturating_sub(chosen_local);
        ui.set_remove_chosen_ask(
            s.fill(
                "lib.remove_chosen_confirm",
                &[
                    ("n", &x.chosen.len().to_string()),
                    ("ws", &chosen_ws.to_string()),
                    ("loc", &chosen_local.to_string()),
                ],
            )
            .into(),
        );

        let news = x.mods.iter().filter(|m| m.pending).count();
        ui.set_news(if news > 0 {
            s.count("lib.ws_pending", news).into()
        } else {
            Default::default()
        });
        let asked = ui.get_asked();
        ui.set_waiting(if x.waiting.is_empty() {
            Default::default()
        } else {
            s.count(
                if asked {
                    "lib.waiting_asked"
                } else {
                    "lib.waiting"
                },
                x.waiting.len(),
            )
            .into()
        });
        ui.set_waiting_items(list(
            x.waiting
                .iter()
                .map(|id| WaitingItem {
                    id: id.to_string().into(),
                    title: STEAM
                        .with_borrow(|k| k.cards.get(id).map(|c| c.card.item.title.clone()))
                        .unwrap_or_else(|| s.t("lib.waiting_item"))
                        .into(),
                })
                .collect(),
        ));

        // Update Detail Panel state if a mod is selected
        let sel_idx = x.selected_key.as_ref().and_then(|key| {
            x.shown
                .iter()
                .position(|&i| &x.mods[i].key == key)
        });
        if let Some(pos) = sel_idx {
            let m = &x.mods[x.shown[pos]];
            let img = load_poster(&mut x.posters, m.poster.as_deref());
            ui.set_selected(pos as i32);
            ui.set_detail(detail_of(s, pos as i32, m, &inside, img, &l));
        } else {
            ui.set_selected(-1);
            ui.set_detail(LibDetail::default());
        }
    });
    update_queue_ui(s);
}

fn detail_of(
    s: &State,
    index: i32,
    m: &LibraryMod,
    inside: &HashMap<String, bool>,
    poster: Option<Image>,
    l: &str,
) -> LibDetail {
    let unused = m.used_in.is_empty() && !inside.contains_key(&m.key);
    let inside_txt = match inside.get(&m.key) {
        Some(true) => s.t("lib.in_profile"),
        Some(false) => s.t("lib.in_profile_off"),
        None => String::new(),
    };
    LibDetail {
        open: true,
        index,
        name: m.name.as_str().into(),
        id: m.id.as_deref().unwrap_or_default().into(),
        author: m.author.as_deref().unwrap_or_default().into(),
        version: m.version_mod.as_deref().unwrap_or_default().into(),
        kind: s.t(&format!("kind.{}", m.kind)).into(),
        java: m.kind == "java",
        source: s.t(&format!("source.{}", m.source)).into(),
        workshop: m.workshop_id.is_some(),
        workshop_id: m
            .workshop_id
            .map(|id| id.to_string())
            .unwrap_or_default()
            .into(),
        size: if m.bytes > 0 {
            texts::size(m.bytes, l)
        } else {
            String::new()
        }
        .into(),
        added: m
            .added
            .filter(|t| *t != 0)
            .map(|t| when::day(t, l))
            .unwrap_or_default()
            .into(),
        folder: m.folder.as_deref().unwrap_or_default().into(),
        description: m.description.as_deref().unwrap_or_default().into(),
        used_in: m.used_in.join(", ").into(),
        unused,
        inside: inside_txt.into(),
        pending: m.pending,
        error: m
            .error
            .as_deref()
            .map(|e| texts::error(e, l))
            .unwrap_or_default()
            .into(),
        can: m.id.is_some(),
        pictured: poster.is_some(),
        poster: poster.unwrap_or_default(),
        initials: initials(&m.name).into(),
        ask: s
            .fill(
                if m.workshop_id.is_some() {
                    "lib.unsubscribe_confirm"
                } else {
                    "detail.trash_confirm"
                },
                &[("n", &m.name)],
            )
            .into(),
    }
}

fn row(
    s: &State,
    m: &LibraryMod,
    inside: &HashMap<String, bool>,
    chosen: bool,
    poster: Option<Image>,
    l: &str,
) -> LibraryRow {
    let unused = m.used_in.is_empty() && !inside.contains_key(&m.key);
    LibraryRow {
        name: m.name.as_str().into(),
        id: m
            .id
            .as_deref()
            .filter(|id| *id != m.name)
            .unwrap_or_default()
            .into(),
        can: m.id.is_some(),
        author: m.author.as_deref().unwrap_or_default().into(),
        source: s.t(&format!("source.{}", m.source)).into(),
        usual: m.source == "workshop",
        kind: s.t(&format!("kind.{}", m.kind)).into(),
        java: m.kind == "java",
        version: m.version_mod.as_deref().unwrap_or_default().into(),
        added: m
            .added
            .filter(|t| *t != 0)
            .map(|t| when::day(t, l))
            .unwrap_or_default()
            .into(),
        added_tip: m
            .added
            .filter(|t| *t != 0)
            .map(|t| when::moment(t, l))
            .unwrap_or_default()
            .into(),
        size: if m.bytes > 0 {
            texts::size(m.bytes, l)
        } else {
            String::new()
        }
        .into(),
        unused,
        used_count: m.used_in.len() as i32,
        pictured: poster.is_some(),
        poster: poster.unwrap_or_default(),
        initials: initials(&m.name).into(),
        error: m
            .error
            .as_deref()
            .map(|e| texts::error(e, l))
            .unwrap_or_default()
            .into(),
        pending: m.pending,
        inside: match inside.get(&m.key) {
            Some(true) => s.t("lib.in_profile"),
            Some(false) => s.t("lib.in_profile_off"),
            None => String::new(),
        }
        .into(),
        inside_off: inside.get(&m.key) == Some(&false),
        workshop: m.workshop_id.is_some(),
        chosen,
        ask: s
            .fill(
                if m.workshop_id.is_some() {
                    "lib.unsubscribe_confirm"
                } else {
                    "detail.trash_confirm"
                },
                &[("n", &m.name)],
            )
            .into(),
    }
}

fn mark(k: usize, shift: bool) {
    SHELF.with_borrow_mut(|x| {
        let Some(i) = x.shown.get(k).copied() else {
            return;
        };
        let put = !x.chosen.contains(&x.mods[i].key);
        let from = x
            .anchor
            .filter(|a| shift && *a < x.shown.len())
            .unwrap_or(k);
        for j in from.min(k)..=from.max(k) {
            let m = &x.mods[x.shown[j]];
            if m.id.is_none() {
                continue;
            }
            if put {
                x.chosen.insert(m.key.clone());
            } else {
                x.chosen.remove(&m.key);
            }
        }
        x.anchor = Some(k);
    });
}

fn add_keys(s: &Rc<State>, keys: Vec<String>, on: bool, clear_chosen: bool) {
    if keys.is_empty() {
        return;
    }
    let ui = s.ui.global::<Library>();
    let to = SHELF.with_borrow(|x| x.target.clone());
    let Some((id, name, sections)) = to.and_then(|id| {
        s.profiles
            .borrow()
            .iter()
            .find(|p| p.id == id)
            .map(|p| (p.id.clone(), p.name.clone(), p.sections.clone()))
    }) else {
        return;
    };
    let section = (!sections.is_empty()).then(|| {
        (ui.get_section() as usize)
            .checked_sub(1)
            .and_then(|i| sections.get(i).cloned())
            .unwrap_or_default()
    });
    let said = s.fill(
        if on { "lib.done_on" } else { "lib.done_off" },
        &[("n", &keys.len().to_string()), ("p", &name)],
    );
    ui.set_busy(true);
    let to = id.clone();
    job(
        move |x| x.add(to, keys, Some(on), section),
        move |s, r| {
            s.ui.global::<Library>().set_busy(false);
            match r {
                Ok(()) => {
                    s.notify(said);
                    if clear_chosen {
                        SHELF.with_borrow_mut(|x| x.chosen.clear());
                    }
                    show(s);
                    if s.open.borrow().id.as_ref() == Some(&id) {
                        profile::load(s);
                    }
                }
                Err(e) => s.fail(&e),
            }
        },
    );
}

fn add(s: &Rc<State>, on: bool) {
    let keys = SHELF.with_borrow(|x| {
        x.mods
            .iter()
            .map(|m| m.key.clone())
            .filter(|k| x.chosen.contains(k))
            .collect::<Vec<_>>()
    });
    add_keys(s, keys, on, true);
}

fn at(k: i32) -> Option<(String, Option<u64>, Option<String>)> {
    SHELF.with_borrow(|x| {
        x.shown.get(k as usize).map(|&i| {
            (
                x.mods[i].key.clone(),
                x.mods[i].workshop_id,
                x.mods[i].folder.clone(),
            )
        })
    })
}

fn uninstall(_: &Rc<State>, k: i32) {
    let Some((key, ws, _)) = at(k) else { return };
    let gone = key.clone();
    attempt(
        move |x| {
            if let Some(id) = ws {
                x.workshop_unsubscribe(id)
            } else {
                x.trash(key)
            }
        },
        move |s, ()| {
            if let Some(id) = ws {
                subscribe::forget(s, id);
            }
            s.notify(s.t(if ws.is_some() {
                "ws.unsubscribed_ok"
            } else {
                "detail.trash_ok"
            }));
            SHELF.with_borrow_mut(|x| {
                x.mods.retain(|m| m.key != gone);
                x.chosen.remove(&gone);
                if x.selected_key.as_deref() == Some(gone.as_str()) {
                    x.selected_key = None;
                }
            });
            show(s);
        },
    );
}

fn uninstall_chosen(s: &Rc<State>) {
    let items: Vec<(String, Option<u64>)> = SHELF.with_borrow(|x| {
        x.mods
            .iter()
            .filter(|m| x.chosen.contains(&m.key))
            .map(|m| (m.key.clone(), m.workshop_id))
            .collect()
    });
    if items.is_empty() {
        return;
    }
    let ui = s.ui.global::<Library>();
    ui.set_busy(true);
    job(
        move |x| {
            let mut removed_keys = Vec::new();
            let mut unsubscribed_ws = Vec::new();
            let mut seen_ws = HashSet::new();
            let mut last_err: Option<String> = None;
            for (key, ws) in items {
                let res = match ws {
                    Some(id) => {
                        if seen_ws.insert(id) {
                            x.workshop_unsubscribe(id)
                        } else {
                            Ok(())
                        }
                    }
                    None => x.trash(key.clone()),
                };
                match res {
                    Ok(()) => {
                        removed_keys.push(key);
                        if let Some(id) = ws {
                            unsubscribed_ws.push(id);
                        }
                    }
                    Err(e) => last_err = Some(e),
                }
            }
            (removed_keys, unsubscribed_ws, last_err)
        },
        |s, (removed_keys, unsubscribed_ws, last_err)| {
            s.ui.global::<Library>().set_busy(false);
            for id in unsubscribed_ws {
                subscribe::forget(s, id);
            }
            let count = removed_keys.len();
            if count > 0 {
                let gone: HashSet<String> = removed_keys.into_iter().collect();
                SHELF.with_borrow_mut(|x| {
                    x.mods.retain(|m| !gone.contains(&m.key));
                    x.chosen.retain(|k| !gone.contains(k));
                    if x.selected_key.as_ref().is_some_and(|k| gone.contains(k)) {
                        x.selected_key = None;
                    }
                });
                s.notify(s.count("lib.remove_chosen_ok", count));
            }
            if let Some(e) = last_err {
                s.fail(&e);
            }
            show(s);
        },
    );
}

pub fn connect(s: &Rc<State>) {
    let ui = s.ui.global::<Library>();
    on!(ui, on_entered, |s| enter(&s));
    on!(ui, on_changed, |s| show(&s));
    on!(ui, on_set_sort, |s, i| {
        s.ui.global::<Library>().set_sort(i);
        if let Some(name) = SORTS.get(i as usize) {
            s.remember("biblioteca-orden", Some(name));
        }
        show(&s);
    });
    on!(ui, on_set_grid, |s, grid| {
        s.ui.global::<Library>().set_grid(grid);
        s.ui.global::<Library>().set_top(0.0);
        s.remember("biblioteca-vista", Some(if grid { "tarjetas" } else { "tabla" }));
    });
    on!(ui, on_set_unused, |s, on| {
        let ui = s.ui.global::<Library>();
        ui.set_only_unused(on);
        ui.set_top(0.0);
        if on {
            ui.set_sort(3);
        }
        show(&s);
    });
    on!(ui, on_pick, |s, k| {
        SHELF.with_borrow_mut(|x| {
            x.selected_key = x
                .shown
                .get(k as usize)
                .map(|&i| x.mods[i].key.clone());
        });
        show(&s);
    });
    on!(ui, on_close_detail, |s| {
        SHELF.with_borrow_mut(|x| x.selected_key = None);
        show(&s);
    });
    on!(ui, on_mark, |s, k, shift| {
        mark(k as usize, shift);
        show(&s);
    });
    on!(ui, on_mark_all, |s| {
        SHELF.with_borrow_mut(|x| {
            let keys: Vec<String> = x
                .shown
                .iter()
                .map(|i| &x.mods[*i])
                .filter(|m| m.id.is_some())
                .map(|m| m.key.clone())
                .collect();
            if keys.iter().all(|k| x.chosen.contains(k)) {
                x.chosen.retain(|k| !keys.contains(k));
            } else {
                x.chosen.extend(keys);
            }
        });
        show(&s);
    });
    on!(ui, on_clear, |s| {
        SHELF.with_borrow_mut(|x| x.chosen.clear());
        show(&s);
    });
    on!(ui, on_set_target, |s, i| {
        SHELF.with_borrow_mut(|x| {
            x.target = s.profiles.borrow().get(i as usize).map(|p| p.id.clone())
        });
        target(&s);
    });
    on!(ui, on_add, |s, on| add(&s, on));
    on!(ui, on_add_one, |s, k, on| {
        if let Some((key, _, _)) = at(k) {
            add_keys(&s, vec![key], on, false);
        }
    });
    on!(ui, on_uninstall, |s, k| uninstall(&s, k));
    on!(ui, on_uninstall_chosen, |s| uninstall_chosen(&s));
    on!(ui, on_open_steam, |s, k| if let Some((_, Some(id), _)) = at(k)
        && let Err(e) = open_outside(&pzmm_core::zb::steam_workshop_url(id))
    {
        s.fail(&e);
    });
    on!(ui, on_open_folder, |s, k| if let Some((_, _, Some(folder))) = at(k)
        && let Err(e) = open_outside(&folder)
    {
        s.fail(&e);
    });
    on!(ui, on_open_waiting, |s, id| workshop::go(
        &s,
        id.parse().ok(),
        false
    ));
    on!(ui, on_download, |_s| {
        let ids = SHELF.with_borrow(|x| x.waiting.clone());
        job(
            move |x| x.workshop_download(ids),
            |s, r| {
                let ui = s.ui.global::<Library>();
                ui.set_download_error("".into());
                match r {
                    Ok(refused) if refused.is_empty() => ui.set_asked(true),
                    Ok(refused) => {
                        let ids = refused
                            .iter()
                            .map(u64::to_string)
                            .collect::<Vec<_>>()
                            .join(", ");
                        ui.set_download_error(
                            s.fill("lib.waiting_refused", &[("ids", &ids)]).into(),
                        );
                    }
                    Err(e) => ui.set_download_error(texts::error(&e, &s.language()).into()),
                }
                show(s);
                poll_queue(s);
            },
        );
    });
}
