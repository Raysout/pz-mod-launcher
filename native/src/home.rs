use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use pzmm_app::{Count, FeaturedItem, PlaceView, ProfileSummary, Unreadable};
use pzmm_core::save_copies::{Place, latest_backup_for};
use pzmm_core::steamworks::{Order, Query};
use slint::{ComponentHandle, Model};

use crate::order::list;
use crate::state::{State, attempt, job, open_outside};
use crate::steam::{self, STEAM};
use crate::zb::{channel_of, update_to_notify};
use crate::{
    Broken, Cover, Home, HomeTab, Profile, Screen, Settings, Shell, Tab, bisect, images, names,
    profile, shell, texts, updates, when, workshop,
};

const HOME_CAT_TAGS: [Option<&str>; 8] = [
    None,                // 0: Trending B42 (from Featured.mods)
    Some("Multiplayer"), // 1: Multiplayer
    Some("Map"),         // 2: Maps
    Some("Vehicles"),    // 3: Vehicles
    Some("Weapons"),     // 4: Weapons
    Some("QoL"),         // 5: QoL
    Some("Items"),       // 6: Items
    None,                // 7: Collections (from Featured.collections)
];

#[derive(Default)]
struct Desk {
    counts: HashMap<String, Count>,
    changes: HashMap<String, Option<pzmm_core::snapshot::SessionDiff>>,
    copies: Vec<(Place, u64, bool)>,
    picked: Option<String>,
    waiting: Vec<String>,
    counting: bool,
    cat: usize,
    cat_loading: bool,
}

thread_local! {
    static DESK: RefCell<Desk> = RefCell::default();
    pub static UNREADABLE: RefCell<Vec<Unreadable>> = const { RefCell::new(Vec::new()) };
}

fn recent(s: &State) -> Vec<ProfileSummary> {
    let mut all = s.profiles.borrow().to_vec();
    all.sort_by_cached_key(|p| {
        (
            std::cmp::Reverse(p.last_use.unwrap_or(0)),
            names::key(&p.name),
        )
    });
    all
}

fn here(s: &State) -> bool {
    s.ui.global::<Shell>().get_screen() == Screen::Home
}

fn enter(s: &Rc<State>) {
    show(s);
    refresh(s);
    steam::revalidate_featured(s);
}

pub fn follow(s: &Rc<State>) {
    if here(s) {
        show(s);
        refresh(s);
        steam::revalidate_featured(s);
    }
}

fn flatten_copies(places: &[PlaceView]) -> Vec<(Place, u64, bool)> {
    let mut out = Vec::new();
    for place_view in places {
        let Some(place) = Place::of(&place_view.place) else {
            continue;
        };
        for save in &place_view.saves {
            for copy in &save.copies {
                out.push((place.clone(), copy.made, copy.damaged));
            }
        }
    }
    out
}

fn refresh(s: &Rc<State>) {
    job(
        |x| x.library_count(),
        |s, n| {
            if let Ok(n) = n {
                s.ui.global::<Home>()
                    .set_mods(s.count("home.n_installed", n).into());
            }
        },
    );
    job(
        |x| x.save_copies(),
        |s, r| {
            if let Ok(places) = r {
                let entries = flatten_copies(&places);
                DESK.with_borrow_mut(|d| d.copies = entries);
                tabs(s);
            }
        },
    );
    DESK.with_borrow_mut(|d| {
        d.waiting = recent(s).into_iter().take(8).rev().map(|p| p.id).collect()
    });
    count_next(s);
}

fn count_next(s: &Rc<State>) {
    let next = DESK.with_borrow_mut(|d| {
        if d.counting {
            return None;
        }
        while let Some(id) = d.waiting.pop() {
            let o = s.open.borrow();
            if o.id.as_ref() != Some(&id) {
                d.counting = true;
                return Some(id);
            }
            if let Some(v) = o.view.as_ref().filter(|v| v.id == id) {
                d.counts.insert(id, v.counts.clone());
            }
        }
        None
    });
    let Some(id) = next else { return tabs(s) };
    let asked = id.clone();
    let asked_ch = id.clone();
    job(
        move |x| (x.counts(asked), x.changes(asked_ch).ok().flatten()),
        move |s, (r, ch)| {
            DESK.with_borrow_mut(|d| {
                d.counting = false;
                if let Ok(c) = r {
                    d.counts.insert(id.clone(), c);
                }
                d.changes.insert(id, ch);
            });
            tabs(s);
            count_next(s);
        },
    );
}

fn tabs(s: &State) {
    let ui = s.ui.global::<Home>();
    let l = s.language();
    let now = s.source.now();
    let all = recent(s);
    DESK.with_borrow_mut(|d| {
        if let Some(v) = &s.open.borrow().view {
            d.counts.insert(v.id.clone(), v.counts.clone());
            d.changes
                .insert(v.id.clone(), s.open.borrow().changes.clone());
        }
        let on = all
            .iter()
            .position(|p| Some(&p.id) == d.picked.as_ref())
            .unwrap_or(0);
        let mut built: Vec<HomeTab> = all
            .iter()
            .map(|p| {
                let c = d.counts.get(&p.id);
                let (kind, text, link) = match c {
                    None => (0, String::new(), String::new()),
                    Some(c) if c.blocks > 0 => (
                        1,
                        s.count("home.n_blockers", c.blocks),
                        s.count("home.not_will_load", c.blocks),
                    ),
                    Some(c) if c.warning > 0 => {
                        (2, s.count("home.n_warnings", c.warning), String::new())
                    }
                    Some(_) => (3, s.t("home.without_conflicts"), String::new()),
                };
                let latest = latest_backup_for(&p.id, d.copies.iter().cloned());
                let (backup, has_backup) = match latest {
                    Some(b) => (
                        s.fill(
                            "home.backup_date",
                            &[("c", &when::ago(Some(b.made as i64), now, &l))],
                        ),
                        true,
                    ),
                    None => (s.t("home.backup_none"), false),
                };
                HomeTab {
                    id: p.id.as_str().into(),
                    name: p.name.as_str().into(),
                    line: s
                        .fill(
                            "home.enabled_of",
                            &[("a", &p.active.to_string()), ("n", &p.total.to_string())],
                        )
                        .into(),
                    used: s
                        .fill(
                            "home.used",
                            &[("c", &when::ago(p.last_use.map(|t| t as i64), now, &l))],
                        )
                        .into(),
                    play: s.fill("home.play_with", &[("p", &p.name)]).into(),
                    kind,
                    state: text.into(),
                    link: link.into(),
                    backup: backup.into(),
                    has_backup,
                    backup_tip: s.t("home.backup_tip").into(),
                    changes: d
                        .changes
                        .get(&p.id)
                        .and_then(|c| c.as_ref())
                        .filter(|c| !c.is_empty())
                        .map(|c| {
                            s.fill(
                                "home.changes_badge",
                                &[("s", &crate::notices::format_changes_summary(s, c))],
                            )
                        })
                        .unwrap_or_default()
                        .into(),
                }
            })
            .collect();
        if built.is_empty() {
            ui.set_has_active(false);
            ui.set_active(HomeTab::default());
            ui.set_others(list(Vec::new()));
        } else {
            let active = built.remove(on.min(built.len() - 1));
            ui.set_has_active(true);
            ui.set_active(active);
            ui.set_others(list(built));
        }
    });
}

pub fn show(s: &Rc<State>) {
    let ui = s.ui.global::<Home>();
    let l = s.language();
    if let Some(e) = &*s.environment.borrow() {
        ui.set_game(e.game.version.as_str().into());
        let from = channel_of(
            e.zb.in_game.as_deref(),
            &e.zb.workshop,
            s.pref("zb-channel").as_deref(),
        );
        let new = update_to_notify(
            e.zb.in_game.as_deref(),
            from.as_deref(),
            &e.zb.workshop,
            None,
        );
        match (e.zb.in_game.as_deref(), new) {
            (Some(_), Some(ver)) => {
                ui.set_zb_kind(1);
                ui.set_zb_label(s.fill("home.zb_update", &[("v", &ver)]).into());
                ui.set_zb_tip(s.fill("home.zb_available", &[("v", &ver)]).into());
            }
            (Some(ver), None) => {
                ui.set_zb_kind(0);
                ui.set_zb_label(s.fill("home.zb_ready", &[("v", ver)]).into());
                ui.set_zb_tip("".into());
            }
            (None, _) => {
                ui.set_zb_kind(2);
                ui.set_zb_label(s.t("home.zb_no").into());
                ui.set_zb_tip("".into());
            }
        }
        ui.set_known(true);
    }
    ui.set_loaded(s.loaded.get());
    tabs(s);
    let broken = UNREADABLE.with_borrow(|u| {
        u.iter()
            .map(|(folder, path, reason)| Broken {
                text: s.fill("home.unreadable", &[("c", folder)]).into(),
                reason: texts::error(reason, &l).into(),
                path: path.as_str().into(),
            })
            .collect()
    });
    ui.set_broken(list(broken));
    playing(s);
    let search = bisect::profiles().map(|(_, origin)| {
        let name = s
            .profiles
            .borrow()
            .iter()
            .find(|p| p.id == origin)
            .map(|p| p.name.clone());
        s.fill("bisect.open_notice", &[("p", &name.unwrap_or(origin))])
    });
    ui.set_bisect(search.unwrap_or_default().into());
    STEAM.with_borrow(|x| {
        ui.set_updating(x.updating);
        let error = x
            .error
            .as_deref()
            .map(|e| texts::error(e, &l))
            .unwrap_or_default();
        ui.set_error(error.into());
        let Some(f) = &x.featured else {
            ui.set_shelf(if x.unread || x.updating {
                0
            } else if x.error.is_some() {
                1
            } else {
                2
            });
            ui.set_read("".into());
            ui.set_lead(list(Vec::new()));
            ui.set_collections(list(Vec::new()));
            return;
        };
        ui.set_read(
            if x.updating {
                s.t("home.connecting")
            } else {
                s.fill(
                    "home.parsed",
                    &[("c", &when::ago(Some(f.parsed as i64), s.source.now(), &l))],
                )
            }
            .into(),
        );
        ui.set_shelf(if f.mods.is_empty() { 4 } else { 3 });
        let col_rows = list(
            f.collections
                .iter()
                .take(24)
                .map(|d| cover(s, d, None, &x.cards))
                .collect(),
        );
        ui.set_collections(col_rows);

        let (cat, loading) = DESK.with_borrow(|d| (d.cat, d.cat_loading));
        ui.set_cat(cat as i32);
        ui.set_cat_loading(loading);
        if loading {
            return;
        }

        let (items, ranked): (Vec<FeaturedItem>, bool) = match cat {
            0 => (f.mods.iter().take(24).cloned().collect(), true),
            7 => (f.collections.iter().take(24).cloned().collect(), false),
            _ => {
                let Some(q) = cat_query(cat) else {
                    ui.set_lead(list(Vec::new()));
                    return;
                };
                let k = steam::key(&q);
                match x.pages.get(&k) {
                    Some(page) => (
                        page.p
                            .items
                            .iter()
                            .take(24)
                            .map(|e| FeaturedItem {
                                id: e.id,
                                title: e.title.clone(),
                                author: e.author.clone(),
                                subscribers: e.subscribers,
                                preview_view: e.preview_view.clone(),
                                collection: e.collection,
                                children: e.children.len(),
                            })
                            .collect(),
                        true,
                    ),
                    None => (Vec::new(), true),
                }
            }
        };

        let rows = list(
            items
                .iter()
                .enumerate()
                .map(|(i, d)| cover(s, d, ranked.then_some(i + 1), &x.cards))
                .collect(),
        );
        pictures(&rows, &items);
        ui.set_lead(rows);
    });
}

fn cat_query(cat: usize) -> Option<Query> {
    let tag = HOME_CAT_TAGS.get(cat).copied().flatten()?;
    Some(Query {
        text: String::new(),
        order: Order::Trend,
        tags: vec!["Build 42".into(), tag.into()],
        page: 1,
        collections: false,
    })
}

fn pick_cat(s: &Rc<State>, cat: usize) {
    let cat = cat.min(HOME_CAT_TAGS.len() - 1);
    let needs_fetch = cat_query(cat).filter(|q| {
        let k = steam::key(q);
        STEAM.with_borrow(|x| {
            x.pages
                .get(&k)
                .is_none_or(|p| steam::is_old(s, p.when))
        })
    });
    DESK.with_borrow_mut(|d| {
        d.cat = cat;
        d.cat_loading = needs_fetch.is_some();
    });
    show(s);
    if let Some(q) = needs_fetch {
        let expected = cat;
        steam::fetch(s, q, move |s, res| {
            let still = DESK.with_borrow_mut(|d| {
                if d.cat == expected {
                    d.cat_loading = false;
                    true
                } else {
                    false
                }
            });
            if still {
                if let Err(e) = res
                    && !s.is_demo()
                {
                    s.fail(&e);
                }
                show(s);
            }
        });
    }
}

fn pictures(rows: &slint::ModelRc<Cover>, items: &[FeaturedItem]) {
    for (i, d) in items
        .iter()
        .enumerate()
        .filter(|(_, d)| !d.preview_view.is_empty())
    {
        let Some(url) = rows.row_data(i).map(|c| c.url) else {
            continue;
        };
        let (rows, id) = (rows.clone(), d.id.to_string());
        images::get(&url, move |p| {
            if let Some(mut c) = rows.row_data(i).filter(|c| c.id == id.as_str()) {
                c.pic = p;
                c.pictured = true;
                rows.set_row_data(i, c);
            }
        });
    }
}

fn cover(
    s: &State,
    d: &FeaturedItem,
    rank: Option<usize>,
    cards: &steam::Kept<u64, Rc<steam::Card>>,
) -> Cover {
    let l = s.language();
    let about = if rank == Some(1) {
        cards.get(&d.id).map_or("", |c| &c.card.description)
    } else {
        ""
    };
    Cover {
        id: d.id.to_string().into(),
        title: d.title.as_str().into(),
        author: d
            .author
            .clone()
            .unwrap_or_else(|| s.t("common.author_unknown"))
            .into(),
        subs: when::compact(d.subscribers, &l).into(),
        rank: rank.map(|n| n.to_string()).unwrap_or_default().into(),
        tip: rank
            .map(|n| s.count("home.rank", n))
            .unwrap_or_default()
            .into(),
        kids: if d.collection {
            s.count("home.n_mods", d.children)
        } else {
            String::new()
        }
        .into(),
        collection: d.collection,
        initials: names::initials(&d.title).into(),
        excerpt: about
            .chars()
            .take(320)
            .collect::<String>()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .into(),
        url: address(d, false).into(),
        ..Default::default()
    }
}

fn address(d: &FeaturedItem, big: bool) -> String {
    images::address(&d.preview_view, 0, if big { 1024 } else { 512 })
}

pub fn playing(s: &State) {
    let ui = s.ui.global::<Home>();
    let o = s.open.borrow();
    ui.set_busy(o.starting || o.playing());
    s.ui.global::<Settings>()
        .set_playing(o.starting || o.playing());
    let name = o
        .session
        .as_ref()
        .and_then(|x| {
            s.profiles
                .borrow()
                .iter()
                .find(|p| p.id == x.profile)
                .map(|p| p.name.clone())
        })
        .unwrap_or_default();
    ui.set_running(
        if o.starting {
            s.t("home.starting")
        } else {
            s.fill("home.playing", &[("p", &name)])
        }
        .into(),
    );
}

pub fn connect(s: &Rc<State>) {
    let ui = s.ui.global::<Home>();
    on!(ui, on_entered, |s| {
        enter(&s);
        updates::show(&s);
    });
    on!(ui, on_pick, |s, id| {
        DESK.with_borrow_mut(|d| d.picked = Some(id.into()));
        tabs(&s);
    });
    on!(ui, on_open, |s, id| profile::choose(&s, &id));
    on!(ui, on_play, |s, id| {
        profile::select(&s, &id);
        profile::play(&s);
    });
    on!(ui, on_conflicts, |s, id| {
        profile::choose(&s, &id);
        s.ui.global::<Profile>().set_tab(Tab::Conflicts);
    });
    on!(ui, on_console, |s| {
        let id = s.open.borrow().session.as_ref().map(|x| x.profile.clone());
        if let Some(id) = id {
            profile::choose(&s, &id);
            s.ui.global::<Profile>().set_tab(Tab::Console);
        }
    });
    on!(ui, on_open_create, |s| {
        let ui = s.ui.global::<Home>();
        ui.set_do_import(
            s.profiles.borrow().is_empty()
                || s.settings
                    .borrow()
                    .as_ref()
                    .is_some_and(|x| x.new_profile.import_game_mods),
        );
        ui.set_importing(false);
        ui.set_creating(true);
    });
    on!(ui, on_create, |s| {
        let ui = s.ui.global::<Home>();
        let import = ui.get_do_import();
        let written = ui.get_name().trim().to_string();
        let name = if written.is_empty() {
            s.t(if import {
                "empty.profiles.imported_name"
            } else {
                "empty.profiles.name_empty"
            })
        } else {
            written
        };
        attempt(
            move |x| x.create(name, import),
            move |s, p| {
                let ui = s.ui.global::<Home>();
                ui.set_name("".into());
                ui.set_creating(false);
                shell::created(s, p, import);
            },
        );
    });
    on!(
        ui,
        on_open_folder,
        |s, path| if let Err(e) = open_outside(&path) {
            s.fail(&e);
        }
    );
    on!(ui, on_update, |s| {
        let cat = DESK.with_borrow(|d| d.cat);
        if let Some(q) = cat_query(cat) {
            DESK.with_borrow_mut(|d| d.cat_loading = true);
            show(&s);
            steam::fetch(&s, q, move |s, res| {
                DESK.with_borrow_mut(|d| {
                    if d.cat == cat {
                        d.cat_loading = false;
                    }
                });
                if let Err(e) = res {
                    s.fail(&e);
                }
                show(s);
            });
        } else {
            steam::update_featured(&s);
        }
    });
    on!(ui, on_set_cat, |s, cat| pick_cat(&s, cat.max(0) as usize));
    on!(ui, on_open_viewpoint, |s| workshop::go_viewpoint(&s));
    on!(ui, on_open_item, |s, id, collection| workshop::go(
        &s,
        id.parse().ok(),
        collection
    ));
    on!(ui, on_workshop, |s, collections| workshop::go(
        &s,
        None,
        collections
    ));
    on!(ui, on_open_zb, |s| s
        .ui
        .global::<Shell>()
        .set_screen(Screen::Zb));
    on!(ui, on_open_saves, |s| s
        .ui
        .global::<Shell>()
        .set_screen(Screen::Saves));
    on!(ui, on_resume, |s| {
        if let Some((id, _)) = bisect::profiles() {
            profile::choose(&s, &id);
            s.ui.global::<Profile>().set_tab(Tab::Console);
        }
    });
}
