use pzmm_core::conflicts::{Finding, Fix, Kind, LuaFn, Pair, Severity, Since};
use pzmm_core::java_review::{Risk, What};
use pzmm_core::lua::{Broken, Fault};
use pzmm_core::plural::pick_ru;
use pzmm_core::zb::ApprovalState;

use crate::groups::Cluster;
use crate::texts::{error_inside, fill, text};
use crate::when;

fn count(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

fn count_ru(n: usize, one: &str, few: &str, many: &str) -> String {
    format!("{n} {}", pick_ru(n as u64, one, few, many))
}

fn quoted(s: &str, l: &str) -> String {
    if l == "en" {
        format!("“{s}”")
    } else {
        format!("«{s}»")
    }
}

macro_rules! say {
    ($l:expr, $ru:literal, $en:literal, $es:literal) => {
        match $l {
            "ru" => format!($ru),
            "en" => format!($en),
            _ => format!($es),
        }
    };
}

pub fn range(a: Option<&str>, b: Option<&str>, l: &str) -> String {
    let key = match (a, b) {
        (Some(_), None) => "common.from",
        (None, Some(_)) => "common.up_to",
        _ => "common.range",
    };
    let (a, b) = (a.unwrap_or("…"), b.unwrap_or("…"));
    fill(key, l, &[("a", a), ("b", b)])
}

fn versions(a: Option<&str>, b: Option<&str>, l: &str) -> String {
    match (a, b) {
        (Some(a), Some(b)) if a == b && !a.is_empty() => a.into(),
        _ => range(a, b, l),
    }
}

pub fn cause(h: &Finding, id: &str, l: &str) -> String {
    match &h.kind {
        Kind::MissingDependency {
            requires,
            inactive_installed,
        } => {
            if !inactive_installed {
                say!(
                    l,
                    "нужен {requires}",
                    "needs {requires}",
                    "falta {requires}"
                )
            } else if h.severity == Severity::Blocks {
                say!(
                    l,
                    "{requires} не загрузится",
                    "{requires} won’t load",
                    "{requires} no carga"
                )
            } else {
                say!(
                    l,
                    "{requires} выключен",
                    "{requires} off",
                    "{requires} inactivo"
                )
            }
        }
        Kind::ModNotFound => say!(l, "не установлен", "not installed", "no instalado"),
        Kind::IdChanged { now } => say!(l, "теперь {now}", "now {now}", "ahora es {now}"),
        Kind::InfoRejected { .. } => {
            say!(
                l,
                "битый mod.info",
                "invalid mod.info",
                "mod.info no válido"
            )
        }
        Kind::WontLoad { because } => {
            let root = because.last().map_or("undefined", String::as_str);
            say!(
                l,
                "{root} не загрузится",
                "{root} won’t load",
                "{root} no carga"
            )
        }
        Kind::RequireTypo { .. } => say!(
            l,
            "ошибка в require",
            "require misspelled",
            "require mal escrito"
        ),
        Kind::Cycle { .. } => say!(l, "цикл порядка", "order cycle", "ciclo de orden"),
        Kind::DuplicatedId { .. } => {
            say!(
                l,
                "установлен дважды",
                "installed twice",
                "instalado dos veces"
            )
        }
        Kind::Incompatible { .. } => say!(l, "несовместим", "incompatible", "incompatible"),
        Kind::GameVersion { min, max, .. } => {
            let which = versions(min.as_deref(), max.as_deref(), l);
            say!(
                l,
                "для игры {which}",
                "for game {which}",
                "para el juego {which}"
            )
        }
        Kind::OnlyB41 => say!(l, "только Build 41", "Build 41 only", "solo Build 41"),
        Kind::NoValidFolder { game } => say!(
            l,
            "нет папки для {game}",
            "no folder for {game}",
            "sin carpeta para {game}"
        ),
        Kind::OverriddenFiles { pairs } => {
            let sum = |of: &dyn Fn(&Pair) -> bool, n: &dyn Fn(&Pair) -> usize| {
                pairs.iter().filter(|p| of(p)).map(n).sum::<usize>()
            };
            let lost = sum(&|p| p.loses == id, &|p| p.total_lost);
            let lose = sum(&|p| p.loses == id, &|p| p.total);
            let win = sum(&|p| p.wins == id, &|p| p.total);
            if lost > 0 {
                let x = match l {
                    "ru" => count_ru(lost, "объект скрипта", "объекта скрипта", "объектов скрипта"),
                    "en" => count(lost, "script object", "script objects"),
                    _ => count(lost, "objeto de script", "objetos de script"),
                };
                say!(l, "теряет {x}", "loses {x}", "pierde {x}")
            } else if lose > 0 {
                let x = match l {
                    "ru" => count_ru(lose, "файл", "файла", "файлов"),
                    "en" => count(lose, "file", "files"),
                    _ => count(lose, "archivo", "archivos"),
                };
                say!(l, "теряет {x}", "loses {x}", "pierde {x}")
            } else if win > 0 {
                let x = match l {
                    "ru" => count_ru(win, "файл", "файла", "файлов"),
                    "en" => count(win, "file", "files"),
                    _ => count(win, "archivo", "archivos"),
                };
                say!(l, "выигрывает {x}", "wins {x}", "gana {x}")
            } else {
                say!(l, "общие файлы", "shares files", "comparte archivos")
            }
        }
        Kind::OverridesGame { total, .. } => match l {
            "ru" => format!(
                "заменяет {} игры",
                count_ru(*total, "файл", "файла", "файлов")
            ),
            "en" => format!(
                "replaces {}",
                count(*total, "game file", "game files")
            ),
            _ => format!("sustituye {total} del juego"),
        },
        Kind::TiledefRepeated { num } => say!(
            l,
            "повтор tiledef {num}",
            "tiledef {num} repeated",
            "tiledef {num} repetido"
        ),
        Kind::LuaGlobalReplaced { total, .. } => match l {
            "ru" => format!(
                "перекрыто {}",
                count_ru(*total, "функция Lua", "функции Lua", "функций Lua")
            ),
            "en" => format!("{} cut off", count(*total, "Lua function", "Lua functions")),
            _ => count(*total, "función Lua anulada", "funciones Lua anuladas"),
        },
        Kind::JavaLinkBroken { .. } => say!(
            l,
            "Java для другой версии игры",
            "Java for another game version",
            "Java de otra versión del juego"
        ),
        Kind::ScriptRedefined {
            total, properties, ..
        } => {
            if *total == 0 {
                say!(
                    l,
                    "одинаковые скрипты",
                    "identical scripts",
                    "scripts idénticos"
                )
            } else if !properties.is_empty() {
                let x = properties[..properties.len().min(2)].join(", ");
                say!(l, "меняет {x}", "changes {x}", "cambia {x}")
            } else {
                match l {
                    "ru" => count_ru(
                        *total,
                        "объект скрипта",
                        "объекта скрипта",
                        "объектов скрипта",
                    ),
                    "en" => count(*total, "script object", "script objects"),
                    _ => count(*total, "objeto de script", "objetos de script"),
                }
            }
        }
        Kind::MapCellsShared { squares, .. } => {
            if *squares == Some(0) {
                say!(
                    l,
                    "общие ячейки без наложения",
                    "map cells, no overlap",
                    "celdas sin pisarse"
                )
            } else {
                say!(
                    l,
                    "наложение карт",
                    "overlapping maps",
                    "mapas que se pisan"
                )
            }
        }
        Kind::MapOverTown { .. } => say!(
            l,
            "карта поверх города",
            "map over a town",
            "mapa sobre un pueblo"
        ),
        Kind::ZbNotInstalled => say!(
            l,
            "нужен ZombieBuddy",
            "needs ZombieBuddy",
            "falta ZombieBuddy"
        ),
        Kind::ZbVersion { zb, ranges } => match ranges.iter().find_map(|(a, _)| a.as_ref()) {
            Some(min) => say!(l, "нужен ZB {min}+", "needs ZB {min}+", "pide ZB {min}+"),
            None => say!(
                l,
                "не для ZB {zb}",
                "not for ZB {zb}",
                "no vale para ZB {zb}"
            ),
        },
        Kind::ZbJarInvalid { .. } => say!(l, "битый JAR", "invalid JAR", "JAR no válido"),
        Kind::ZbJarMissing { .. } => say!(l, "нет JAR", "JAR missing", "falta el JAR"),
        Kind::ZbRepeatedPackage { .. } => say!(
            l,
            "общий Java-пакет",
            "same Java package",
            "paquete Java repetido"
        ),
        Kind::ZbIncompatibleGame { .. } => say!(
            l,
            "устаревший ZombieBuddy",
            "ZombieBuddy too old",
            "ZombieBuddy antiguo"
        ),
        Kind::ZbApproval {
            state: ApprovalState::Denied,
            ..
        } => say!(l, "отклонён в ZB", "denied in ZB", "denegado en ZB"),
        Kind::ZbApproval { .. } => say!(l, "не одобрен", "not approved", "sin aprobar"),
        Kind::ZbModNotEnabled => say!(
            l,
            "ZombieBuddy выключен",
            "ZombieBuddy off",
            "ZombieBuddy inactivo"
        ),
        Kind::JavaPatchOverlap { .. } => say!(
            l,
            "один метод игры",
            "same game method",
            "mismo método del juego"
        ),
        Kind::SectionOrder { needs, .. } => say!(
            l,
            "{needs} в разделе ниже",
            "{needs} in a later section",
            "{needs} en una sección posterior"
        ),
        Kind::SectionSoftRule { after, .. } => say!(
            l,
            "после {after}: не применено",
            "after {after}: not applied",
            "tras {after}: no se aplica"
        ),
        Kind::ModifiedInstall { .. } => {
            say!(l, "игра изменена", "game modified", "juego modificado")
        }
        Kind::MemoryShort { .. } => say!(l, "мало памяти", "low memory", "poca memoria"),
        Kind::WorkshopGone { .. } => say!(l, "удалён из Workshop", "withdrawn", "retirado"),
        Kind::WorkshopLeft { .. } => say!(l, "заброшен", "not maintained", "sin mantener"),
        Kind::LuaBroken { .. } => say!(l, "сломанный Lua", "broken Lua", "Lua roto"),
        Kind::JavaCan {
            since: Since::NotBySteam,
            ..
        } => say!(
            l,
            "изменён на этом ПК",
            "changed on this PC",
            "cambió en tu PC"
        ),
        Kind::JavaCan { .. } => say!(l, "проверьте Java", "check its Java", "mira su Java"),
    }
}

pub fn why(h: &Finding, l: &str) -> String {
    match &h.kind {
        Kind::OnlyB41 => text("conflict.why.b41", l),
        Kind::GameVersion { min, max, game } => fill(
            "conflict.why.version",
            l,
            &[
                ("r", &versions(min.as_deref(), max.as_deref(), l)),
                ("g", game),
            ],
        ),
        Kind::NoValidFolder { game } => fill("conflict.why.nofolder", l, &[("g", game)]),
        Kind::ModNotFound => text("conflict.why.notfound", l),
        Kind::IdChanged { now } => fill("conflict.why.renamed", l, &[("i", now)]),
        Kind::InfoRejected { line } => fill("conflict.why.rejected", l, &[("l", line)]),
        Kind::MissingDependency {
            requires,
            inactive_installed,
        } => fill(
            &format!("conflict.why.{}", missing(h, *inactive_installed)),
            l,
            &[("r", requires)],
        ),
        Kind::WontLoad { because } => {
            let chain: Vec<_> = because.iter().map(|b| quoted(b, l)).collect();
            fill("conflict.why.wontload", l, &[("c", &chain.join(" → "))])
        }
        Kind::WorkshopGone { .. } => text("conflict.why.gone", l),
        Kind::WorkshopLeft { says } => fill("conflict.why.left", l, &[("s", says)]),
        _ => finding(h, l),
    }
}

fn missing(h: &Finding, installed: bool) -> &'static str {
    match (installed, h.severity) {
        (false, _) => "missing_none",
        (true, Severity::Blocks) => "missing_broken",
        (true, _) => "missing_off",
    }
}

pub fn cluster_title(c: &Cluster, l: &str) -> String {
    let n = c.entries.len().to_string();
    let h = &c.entries[0].findings[0];
    let say = |key: &str, more: &[(&str, &str)]| {
        fill(
            &format!("conflict.cluster.{key}"),
            l,
            &[&[("n", n.as_str())], more].concat(),
        )
    };
    match &h.kind {
        Kind::OnlyB41 => say("b41", &[]),
        Kind::GameVersion { game, .. } => say("version", &[("g", game)]),
        Kind::NoValidFolder { game } => say("nofolder", &[("g", game)]),
        Kind::ModNotFound => say("notfound", &[]),
        Kind::IdChanged { .. } => say("renamed", &[]),
        Kind::InfoRejected { .. } => say("rejected", &[]),
        Kind::RequireTypo { .. } => say("typo", &[]),
        Kind::MissingDependency {
            requires,
            inactive_installed,
        } => say(missing(h, *inactive_installed), &[("r", requires)]),
        Kind::WontLoad { because } => say(
            "wontload",
            &[("r", because.last().map_or("", String::as_str))],
        ),
        _ => finding(h, l),
    }
}

pub fn risk(r: &Risk, l: &str) -> String {
    let what = match r.what {
        What::Programs => say!(
            l,
            "Запускает другие программы",
            "Starts other programs",
            "Abre otros programas"
        ),
        What::Internet => say!(
            l,
            "Выходит в интернет",
            "Connects to the internet",
            "Se conecta a internet"
        ),
        What::Native => say!(
            l,
            "Использует нативный код (не Java)",
            "Uses native code (not Java)",
            "Usa código nativo (no es Java)"
        ),
        What::LoadsCode => say!(
            l,
            "Подгружает код вне своего JAR",
            "Loads code that isn’t in its JAR",
            "Carga código que no está en su JAR"
        ),
        What::Hidden => say!(
            l,
            "Скрывает файл под другим расширением",
            "Hides a file under a different extension",
            "Esconde un archivo con otra extensión"
        ),
        What::Obfuscated => say!(
            l,
            "Имена в коде обфусцированы",
            "The names in its code are hidden",
            "Los nombres de su código están ocultos"
        ),
        What::Loose => say!(
            l,
            "Содержит отдельный исполняемый файл",
            "Brings a loose program",
            "Trae un programa suelto"
        ),
        What::Script => say!(
            l,
            "Содержит отдельный скрипт",
            "Brings a loose script",
            "Trae un script suelto"
        ),
        What::Unreadable => say!(
            l,
            "Содержит нечитаемый код",
            "Has code that can’t be read",
            "Tiene código que no se puede leer"
        ),
        What::Text => say!(
            l,
            "Содержит строку, типичную для вредоносного ПО",
            "Contains a text malware often uses",
            "Contiene un texto habitual en programas maliciosos"
        ),
        What::Files => say!(
            l,
            "Записывает или удаляет файлы",
            "Writes or deletes files",
            "Escribe o borra archivos"
        ),
        What::Reflection => say!(
            l,
            "Использует рефлексию (доступ внутрь чужого кода)",
            "Uses reflection (reaches the inside of other code)",
            "Usa reflexión (accede por dentro a otro código)"
        ),
        What::Patches => say!(
            l,
            "Меняет классы во время работы игры",
            "Changes classes while the game runs",
            "Cambia clases mientras el juego funciona"
        ),
        What::Clipboard => say!(
            l,
            "Использует буфер обмена или мышь",
            "Uses the clipboard or the mouse",
            "Usa el portapapeles o el ratón"
        ),
    };
    let more = match r.times.saturating_sub(1) {
        0 => String::new(),
        n => say!(l, " и ещё {n}", " and {n} more", " y {n} más"),
    };
    let (at, with) = (&r.at, &r.with);
    match (at.is_empty(), with.is_empty()) {
        (true, _) => what,
        (_, true) => format!("{what}: {at}{more}"),
        _ => say!(
            l,
            "{what}: {with} в {at}{more}",
            "{what}: {with} in {at}{more}",
            "{what}: {with} en {at}{more}"
        ),
    }
}

fn called_fine(h: &Finding) -> bool {
    h.fixes.iter().any(|f| matches!(f, Fix::Fine(_, false)))
}

pub fn risks(h: &Finding, l: &str) -> String {
    let Kind::JavaCan { risks, .. } = &h.kind else {
        return String::new();
    };
    risks
        .iter()
        .map(|r| format!("\n· {}", risk(r, l)))
        .collect()
}

pub fn broken(file: &str, b: &Broken, l: &str) -> String {
    let line = b.line;
    let why = match &b.fault {
        Fault::Text => say!(
            l,
            "незакрытая строка",
            "a text is not closed",
            "hay un texto sin cerrar"
        ),
        Fault::Long => say!(
            l,
            "незакрытая длинная строка или комментарий",
            "a long text or comment is not closed",
            "hay un texto o un comentario largo sin cerrar"
        ),
        Fault::Open(x) => say!(
            l,
            "«{x}» в этой строке не закрыт",
            "the “{x}” on this line is never closed",
            "el «{x}» de esta línea no se cierra"
        ),
        Fault::Close(x) => say!(
            l,
            "лишний «{x}»",
            "there is one “{x}” too many",
            "sobra un «{x}»"
        ),
    };
    say!(
        l,
        "{file}, строка {line}: {why}",
        "{file}, line {line}: {why}",
        "{file}, línea {line}: {why}"
    )
}

pub fn gb(mb: f64, l: &str) -> String {
    let v = mb / 1024.0;
    let digits = usize::from((v - v.round()).abs() >= 0.05);
    let unit = if l == "ru" { "ГБ" } else { "GB" };
    format!("{} {unit}", when::decimal(v, digits, l))
}

fn fix_mod(a: &Fix) -> String {
    match a {
        Fix::Win(x, _)
        | Fix::Keep(x, _)
        | Fix::MoveToSection(x, _)
        | Fix::UseId(_, x)
        | Fix::Enable(x)
        | Fix::Disable(x)
        | Fix::RemoveCopy(x) => x.clone(),
        Fix::OpenWorkshop(id) => id.to_string(),
        Fix::Accept(_) | Fix::UpdateZb | Fix::ProfileSettings | Fix::Fine(..) => String::new(),
    }
}

fn fix_name(a: &Fix) -> &'static str {
    match a {
        Fix::Enable(_) => "Enable",
        Fix::Disable(_) => "Disable",
        Fix::OpenWorkshop(_) => "OpenWorkshop",
        Fix::UpdateZb => "UpdateZb",
        Fix::Win(..) => "Win",
        Fix::Accept(_) => "Accept",
        Fix::RemoveCopy(_) => "RemoveCopy",
        Fix::Keep(..) => "Keep",
        Fix::MoveToSection(..) => "MoveToSection",
        Fix::UseId(..) => "UseId",
        Fix::ProfileSettings => "ProfileSettings",
        Fix::Fine(_, true) => "Fine",
        Fix::Fine(_, false) => "FineOff",
    }
}

pub fn fix(a: &Fix, l: &str, name: impl Fn(&str) -> String) -> String {
    let section = match a {
        Fix::MoveToSection(_, s) if s.is_empty() => text("sections.none", l),
        Fix::MoveToSection(_, s) => s.clone(),
        _ => String::new(),
    };
    let of = fix_mod(a);
    let of = if matches!(a, Fix::UseId(..)) {
        of
    } else {
        name(&of)
    };
    fill(
        &format!("conflict.fix.{}", fix_name(a)),
        l,
        &[("d", &of), ("s", &section)],
    )
}

pub fn fix_help(a: &Fix, l: &str) -> Option<String> {
    let names = |r: &[String]| {
        r.iter()
            .map(|x| format!("«{x}»"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let key = format!("conflict.fix.{}_help", fix_name(a));
    match a {
        Fix::Win(d, r) => Some(fill(&key, l, &[("d", d), ("r", &names(r))])),
        Fix::Keep(_, r) => Some(fill(&key, l, &[("r", &names(r))])),
        Fix::Accept(_) | Fix::MoveToSection(..) | Fix::UseId(..) | Fix::Fine(_, true) => {
            Some(text(&key, l))
        }
        _ => None,
    }
}

pub fn pair(p: &Pair, l: &str) -> String {
    let (wins, loses) = (&p.wins, &p.loses);
    let mut parts = vec![if p.total == 0 {
        say!(
            l,
            "«{wins}» и «{loses}» используют общие файлы",
            "“{wins}” and “{loses}” share files",
            "«{wins}» y «{loses}» comparten archivos"
        )
    } else {
        let n = match l {
            "ru" => count_ru(p.total, "файле", "файлах", "файлах"),
            "en" => count(p.total, "file", "files"),
            _ => count(p.total, "archivo", "archivos"),
        };
        say!(
            l,
            "«{wins}» перезаписывает «{loses}» в {n}",
            "“{wins}” overrides “{loses}” in {n}",
            "«{wins}» pisa a «{loses}» en {n}"
        )
    }];
    if p.total_lost > 0 {
        let n = match l {
            "ru" => count_ru(
                p.total_lost,
                "объект скрипта",
                "объекта скрипта",
                "объектов скрипта",
            ),
            "en" => count(p.total_lost, "script object", "script objects"),
            _ => count(p.total_lost, "objeto de script", "objetos de script"),
        };
        parts.push(say!(
            l,
            "«{loses}» теряет {n}",
            "“{loses}” loses {n}",
            "«{loses}» pierde {n}"
        ));
    }
    if p.identical > 0 {
        parts.push(match l {
            "ru" => count_ru(p.identical, "совпадающий", "совпадающих", "совпадающих"),
            "en" => format!("{} identical", p.identical),
            _ => count(p.identical, "idéntico", "idénticos"),
        });
    }
    if p.total_not_load > 0 {
        let n = p.total_not_load;
        parts.push(say!(
            l,
            "{n} игра не загружает",
            "{n} the game doesn’t load",
            "{n} que el juego no carga"
        ));
    }
    if p.related {
        parts.push(say!(
            l,
            "один требует другой или они из одного элемента Workshop — скорее всего так задумано",
            "one requires the other or both come from the same Workshop item, likely intended",
            "uno requiere al otro o son del mismo elemento del Workshop: seguramente es a propósito"
        ));
    } else if p.accepted {
        parts.push(say!(
            l,
            "вы оставили как есть",
            "you kept it this way",
            "lo diste por bueno"
        ));
    }
    parts.join(" · ")
}

pub fn lua(f: &LuaFn, wins: Option<&str>, l: &str) -> String {
    let lost: Vec<_> = f
        .lost
        .iter()
        .map(|x| {
            format!(
                "{} ({}{})",
                x.mod_id,
                x.at,
                if !x.wraps {
                    ""
                } else {
                    match l {
                        "ru" => ", оборачивал её",
                        "en" => ", wrapped it",
                        _ => ", la envolvía",
                    }
                }
            )
        })
        .collect();
    let lost = lost.join(", ");
    let who = wins.unwrap_or(match l {
        "ru" => "игра",
        "en" => "the game",
        _ => "el juego",
    });
    let (name, at) = (&f.name, &f.wins_at);
    let table = &name[..name.rfind('.').unwrap_or(name.len().saturating_sub(1))];
    if f.remade {
        say!(
            l,
            "{name}: {who} пересоздаёт {table} в {at}, затирая её · теряется: {lost}",
            "{name}: {who} makes {table} again in {at}, which wipes it · lost: {lost}",
            "{name}: {who} vuelve a crear {table} en {at} y la borra · se pierde: {lost}"
        )
    } else {
        say!(
            l,
            "{name}: побеждает {who} в {at} · теряется: {lost}",
            "{name}: {who} in {at} · lost: {lost}",
            "{name}: manda {who} en {at} · se pierde: {lost}"
        )
    }
}

pub fn finding(h: &Finding, l: &str) -> String {
    let said = sentence(h, l);
    if called_fine(h) && !matches!(h.kind, Kind::JavaCan { .. }) {
        return format!("{said} {}", text("conflict.fine_said", l));
    }
    said
}

fn sentence(h: &Finding, l: &str) -> String {
    let m = h.mods.join(", ");
    let ms = h
        .mods
        .iter()
        .map(|m| quoted(m, l))
        .collect::<Vec<_>>()
        .join(", ");
    match &h.kind {
        Kind::MissingDependency {
            requires: r,
            inactive_installed,
        } => match (inactive_installed, h.severity) {
            (true, Severity::Blocks) => say!(
                l,
                "«{m}» требует «{r}», который установлен, но игра не сможет его загрузить. «{m}» тоже не загрузится.",
                "“{m}” requires “{r}”, which is installed but the game can’t load it. It won’t load “{m}” either.",
                "«{m}» requiere «{r}», que está instalado pero el juego no podrá cargarlo. Tampoco cargará «{m}»."
            ),
            (true, _) => say!(
                l,
                "«{m}» требует «{r}», который установлен, но выключен. Игра всё равно загрузит его прямо перед «{m}»; включите его, чтобы видеть в списке.",
                "“{m}” requires “{r}”, which is installed but not enabled. The game loads it anyway, right before “{m}”; enable it to see it in the list.",
                "«{m}» requiere «{r}», que está instalado pero no activo. El juego lo cargará igualmente, justo antes de «{m}»; actívalo para verlo en la lista."
            ),
            _ => say!(
                l,
                "«{m}» требует «{r}», который не установлен. Игра не загрузит «{m}» и не сообщит почему.",
                "“{m}” requires “{r}”, which isn’t installed. The game won’t load “{m}” and won’t say why.",
                "«{m}» requiere «{r}», que no está instalado. El juego no cargará «{m}» y no avisará."
            ),
        },
        Kind::ModNotFound => say!(
            l,
            "«{m}» есть в профиле, но не установлен.",
            "“{m}” is in the profile but isn’t installed.",
            "«{m}» está en el perfil pero no está instalado."
        ),
        Kind::IdChanged { now } => say!(
            l,
            "Обновление изменило ID мода «{m}»: теперь это «{now}». Игра ищет старый ID, не находит и не загрузит мод.",
            "An update changed the ID of “{m}”: it is now “{now}”. The game looks for the old one, doesn’t find it and won’t load the mod.",
            "Una actualización cambió el ID de «{m}»: ahora es «{now}». El juego busca el de antes, no lo encuentra y no cargará el mod."
        ),
        Kind::InfoRejected { line } => say!(
            l,
            "Игра не загрузит «{m}»: не принимает строку «{line}» в mod.info. Исправить это может только автор мода.",
            "The game won’t load “{m}”: it doesn’t accept the line “{line}” of its mod.info. Only its author can fix it.",
            "El juego no cargará «{m}»: no acepta la línea «{line}» de su mod.info. Solo puede arreglarlo su autor."
        ),
        Kind::WontLoad { because } => {
            let chain = because
                .iter()
                .map(|b| quoted(b, l))
                .collect::<Vec<_>>()
                .join(" → ");
            let root = because.last().map_or("undefined", String::as_str);
            say!(
                l,
                "«{m}» не загрузится: ему нужен {chain}, а «{root}» не загружается (см. его предупреждение).",
                "“{m}” won’t load: it needs {chain}, and “{root}” doesn’t load (see its own finding).",
                "«{m}» no cargará: necesita {chain}, y «{root}» no carga (mira su propio aviso)."
            )
        }
        Kind::Cycle { hard, .. } => {
            let why = match (hard, l) {
                (false, _) => ".",
                (true, "ru") => {
                    ": они требуют друг друга. Игра загружает зависимости без проверки циклов и падает при запуске (StackOverflowError). Отключите один из них."
                }
                (true, "en") => {
                    ": each requires the other. The game loads requirements first without checking for loops, so it closes on startup (StackOverflowError). Disable one of them."
                }
                (true, _) => {
                    ": cada uno requiere al otro. El juego carga los requisitos primero sin vigilar los bucles, así que se cierra al arrancar (StackOverflowError). Desactiva uno de ellos."
                }
            };
            say!(
                l,
                "Цикл порядка загрузки между {ms}{why}",
                "Load order cycle between {ms}{why}",
                "Ciclo de orden entre {ms}{why}"
            )
        }
        Kind::DuplicatedId {
            keys,
            used: Some(used),
        } => {
            let others = keys
                .iter()
                .filter(|k| *k != used)
                .cloned()
                .collect::<Vec<_>>()
                .join(", ");
            say!(
                l,
                "«{m}» установлен в нескольких местах. Игра использует {used} и игнорирует {others}.",
                "“{m}” is installed in more than one place. The game uses {used} and ignores {others}.",
                "«{m}» está instalado en varios sitios. El juego usa {used} e ignora {others}."
            )
        }
        Kind::DuplicatedId { keys, used: None } => {
            let all = keys.join(", ");
            say!(
                l,
                "«{m}» установлен в нескольких местах: {all}.",
                "“{m}” is installed in more than one place: {all}.",
                "«{m}» está instalado en varios sitios: {all}."
            )
        }
        Kind::RequireTypo { empty: true, .. } => say!(
            l,
            "«{m}»: в mod.info пустой require= или две запятые подряд. Игра не загрузит «{m}» и не сообщит почему.",
            "“{m}”: its mod.info has an empty require=, or one with two commas in a row. The game won’t load “{m}” and doesn’t say why.",
            "«{m}»: su mod.info tiene un require= vacío o con dos comas seguidas. El juego no cargará «{m}» y no dice por qué."
        ),
        Kind::RequireTypo {
            spaced,
            semicolon,
            ignored,
            ..
        } => {
            let lost = spaced
                .iter()
                .chain(semicolon)
                .map(|r| quoted(r, l))
                .collect::<Vec<_>>()
                .join(", ");
            let ignored = ignored.join(", ");
            if lost.is_empty() {
                say!(
                    l,
                    "«{m}»: игра игнорирует часть require ({ignored}): «Require=» с заглавной буквы или несколько строк require= подряд.",
                    "“{m}”: the game ignores part of its require ({ignored}): “Require=” with a capital letter, or a require= line followed by another one.",
                    "«{m}»: el juego no lee parte de su require ({ignored}): «Require=» con mayúscula, o una línea require= seguida de otra."
                )
            } else {
                say!(
                    l,
                    "«{m}»: игра читает его require как {lost} (пробел или точка с запятой в mod.info), не находит и не загрузит «{m}».",
                    "“{m}”: the game reads its require as {lost} (a space or a semicolon in mod.info), doesn’t find it and won’t load “{m}”.",
                    "«{m}»: el juego lee su require como {lost} (un espacio o un punto y coma en mod.info), no lo encuentra y no cargará «{m}»."
                )
            }
        }
        Kind::Incompatible { .. } if h.mods.len() > 2 => {
            let n = h.mods.len();
            let mods_w = count_ru(n, "мод", "мода", "модов");
            say!(
                l,
                "{mods_w} не должны работать вместе: {ms}. Игра всё равно загрузит их все; выберите один.",
                "{n} mods that must not go together: {ms}. The game loads them all anyway; choose which one to keep.",
                "{n} mods que no deben ir juntos: {ms}. El juego los carga todos igualmente; elige con cuál quedarte."
            )
        }
        Kind::Incompatible { declared } => {
            let of = |i: usize| h.mods.get(i).cloned().unwrap_or_default();
            let (a, b) = (of(0), of(1));
            let (who, whom) = declared.first().cloned().unwrap_or((a.clone(), b.clone()));
            let says = if declared.len() > 1 {
                say!(
                    l,
                    "«{a}» и «{b}» отмечены как несовместимые друг с другом",
                    "“{a}” and “{b}” say they don’t work together",
                    "«{a}» y «{b}» dicen que no funcionan juntos"
                )
            } else {
                say!(
                    l,
                    "«{who}» указывает, что несовместим с «{whom}»",
                    "“{who}” says it doesn’t work with “{whom}”",
                    "«{who}» dice que no funciona con «{whom}»"
                )
            };
            say!(
                l,
                "{says}. Игра всё равно загрузит оба; оставьте один.",
                "{says}. The game loads both anyway; keep one.",
                "{says}. El juego carga los dos igualmente; quédate con uno."
            )
        }
        Kind::GameVersion { min, max, game } => {
            let r = range(min.as_deref(), max.as_deref(), l);
            say!(
                l,
                "«{m}» сделан для версии игры {r}, а у вас {game}. Игра его не загрузит.",
                "“{m}” is for game {r} and you have {game}. The game won’t load it.",
                "«{m}» es para el juego {r} y tienes {game}. El juego no lo cargará."
            )
        }
        Kind::OnlyB41 => say!(
            l,
            "«{m}» — мод для Build 41. Build 42 его не загрузит.",
            "“{m}” is a Build 41 mod. Build 42 doesn’t load it.",
            "«{m}» es un mod de Build 41. Build 42 no lo carga."
        ),
        Kind::NoValidFolder { game } => say!(
            l,
            "У «{m}» нет папки для версии игры {game}.",
            "“{m}” has no folder for game {game}.",
            "«{m}» no tiene carpeta para el juego {game}."
        ),
        Kind::OverriddenFiles { pairs } => overridden(h, pairs, &ms, l),
        Kind::OverridesGame {
            total, behavior, ..
        } => {
            let n = match l {
                "ru" => count_ru(*total, "файл игры", "файла игры", "файлов игры"),
                "en" => count(*total, "game file", "game files"),
                _ => count(*total, "archivo", "archivos"),
            };
            if *behavior > 0 {
                say!(
                    l,
                    "«{m}» заменяет {n}, из них {behavior} — Lua или скрипты: он меняет механику игры, и обновления игры для этой части не применятся, пока мод включён.",
                    "“{m}” replaces {n}, {behavior} of them Lua or scripts: it changes how the game plays, and a game update to that part will not reach you while it is enabled.",
                    "«{m}» sustituye {n} del juego, {behavior} de Lua o scripts: cambia cómo funciona el juego, y si una actualización del juego toca esa parte no te llegará mientras esté activo."
                )
            } else {
                say!(
                    l,
                    "«{m}» заменяет {n}, без Lua и скриптов: меняет только графику, звуки или анимации, а не механику.",
                    "“{m}” replaces {n}, no Lua or scripts: it changes how things look, sound or animate, not how the game plays.",
                    "«{m}» sustituye {n} del juego, ninguno de Lua ni de scripts: cambia cómo se ve, suena o se anima, no cómo funciona."
                )
            }
        }
        Kind::TiledefRepeated { num } => say!(
            l,
            "{ms} используют одинаковый номер tiledef {num}.",
            "{ms} use the same tiledef number {num}.",
            "{ms} usan el mismo número de tiledef {num}."
        ),
        Kind::JavaLinkBroken { total, game, .. } => {
            let n = match l {
                "ru" => count_ru(*total, "элементу", "элементам", "элементам"),
                "en" => count(*total, "thing", "things"),
                _ => count(*total, "cosa", "cosas"),
            };
            say!(
                l,
                "«{m}» собран под другую версию игры: его Java-код обращается к {n}, которых нет в {game}, поэтому эта часть падает при работе (NoSuchFieldError, NoSuchMethodError…). Проверьте обновления мода.",
                "“{m}” was built for another version of the game: its Java code uses {n} that {game} does not have, so that part fails when it runs (NoSuchFieldError, NoSuchMethodError…). Look for an update of the mod.",
                "«{m}» está hecho para otra versión del juego: su código Java usa {n} que {game} no tiene, así que esa parte falla al ejecutarse (NoSuchFieldError, NoSuchMethodError…). Busca una actualización del mod."
            )
        }
        Kind::LuaGlobalReplaced { .. } => lua_replaced(h, l),
        Kind::ScriptRedefined { .. } => script_redefined(h, &ms, l),
        Kind::MapCellsShared {
            maps: (a, b),
            cells,
            sample,
            squares,
        } => {
            let n = match l {
                "ru" => count_ru(*cells, "ячейке", "ячейках", "ячейках"),
                "en" => count(*cells, "cell", "cells"),
                _ => count(*cells, "celda", "celdas"),
            };
            let n_acc = count_ru(*cells, "общую ячейку", "общие ячейки", "общих ячеек");
            let s = sample.join(", ");
            match squares {
                Some(0) => say!(
                    l,
                    "Карты «{a}» и «{b}» делят {n_acc} ({s}), но занимают разные клетки — обе появятся целиком.",
                    "Maps “{a}” and “{b}” share {n} ({s}) but fill different squares, so both show up whole.",
                    "Los mapas «{a}» y «{b}» comparten {n} ({s}) pero ocupan casillas distintas, así que los dos salen enteros."
                ),
                None => say!(
                    l,
                    "Карты «{a}» и «{b}» делят {n_acc} ({s}), но их файлы не удалось измерить. При совпадении победит «{a}», так как стоит выше в порядке карт (вкладка «Карты»).",
                    "Maps “{a}” and “{b}” share {n} ({s}) and their files couldn’t be measured. Where they overlap, “{a}” wins because it comes first in the map order (Maps tab).",
                    "Los mapas «{a}» y «{b}» comparten {n} ({s}) y no se pudieron medir sus archivos. Donde coincidan, manda «{a}» porque va antes en el orden de mapas (pestaña Mapas)."
                ),
                Some(q) => {
                    let same = match (q, l) {
                        (1, "ru") => "одну и ту же клетку".to_string(),
                        (q, "ru") => format!(
                            "одни и те же {}",
                            count_ru(*q as usize, "клетку", "клетки", "клеток")
                        ),
                        (1, "en") => "square".to_string(),
                        (q, "en") => format!("{q} squares"),
                        (1, _) => "la misma casilla".to_string(),
                        (q, _) => format!("las mismas {q} casillas"),
                    };
                    say!(
                        l,
                        "Карты «{a}» и «{b}» занимают {same} в {n} ({s}). Там побеждает «{a}», потому что идёт раньше в порядке карт (вкладка «Карты»).",
                        "Maps “{a}” and “{b}” fill the same {same} in {n} ({s}). There “{a}” wins because it comes first in the map order (Maps tab).",
                        "Los mapas «{a}» y «{b}» ocupan {same} en {n} ({s}). Ahí manda «{a}» porque va antes en el orden de mapas (pestaña Mapas)."
                    )
                }
            }
        }
        Kind::MapOverTown { map, cells } => {
            let n = match l {
                "ru" => count_ru(*cells, "городскую ячейку", "городские ячейки", "городских ячеек"),
                "en" => count(*cells, "town cell", "town cells"),
                _ => count(*cells, "celda", "celdas"),
            };
            say!(
                l,
                "Карта «{map}» перекрывает {n} базовой игры и заменяет постройки на занятых клетках.",
                "Map “{map}” covers {n} of the base game and replaces what was there on the squares it fills.",
                "El mapa «{map}» ocupa {n} de pueblo del juego y cambia lo que había en las casillas que rellena."
            )
        }
        Kind::ZbNotInstalled => say!(
            l,
            "«{m}» — это Java-мод, а ZombieBuddy не установлен.",
            "“{m}” is a Java mod and ZombieBuddy isn’t installed.",
            "«{m}» es un mod Java y ZombieBuddy no está instalado."
        ),
        Kind::ZbVersion { zb, ranges } => {
            let all: Vec<_> = ranges
                .iter()
                .map(|(a, b)| range(a.as_deref(), b.as_deref(), l))
                .collect();
            let all = all.join(match l {
                "ru" => " или ",
                "en" => " or ",
                _ => " o ",
            });
            say!(
                l,
                "«{m}» не подходит для ZombieBuddy {zb} (требуется {all}). Его Java-часть не загрузится.",
                "“{m}” doesn’t fit ZombieBuddy {zb} (needs {all}). Its Java part won’t load.",
                "«{m}» no vale para ZombieBuddy {zb} (pide {all}). Su parte Java no se cargará."
            )
        }
        Kind::ZbJarInvalid { reason } => say!(
            l,
            "«{m}»: некорректный Java mod.info ({reason}).",
            "“{m}”: invalid Java mod.info ({reason}).",
            "«{m}»: mod.info Java no válido ({reason})."
        ),
        Kind::ZbJarMissing { jar } => say!(
            l,
            "«{m}»: отсутствует JAR-файл {jar}.",
            "“{m}”: the JAR {jar} is missing.",
            "«{m}»: falta el JAR {jar}."
        ),
        Kind::ZbRepeatedPackage { pkg, load } => say!(
            l,
            "{ms} используют общий Java-пакет {pkg}. ZombieBuddy загрузит только «{load}».",
            "{ms} use the Java package {pkg}. ZombieBuddy only loads “{load}”.",
            "{ms} usan el paquete Java {pkg}. ZombieBuddy solo carga «{load}»."
        ),
        Kind::ZbIncompatibleGame { zb, game, .. } => say!(
            l,
            "ZombieBuddy {zb} не загружает Java-моды в игре версии {game}. Обновите ZombieBuddy.",
            "ZombieBuddy {zb} doesn’t load Java mods on game {game}. Update ZombieBuddy.",
            "ZombieBuddy {zb} no carga mods Java en el juego {game}. Actualiza ZombieBuddy."
        ),
        Kind::ZbApproval { state, policy } => match state {
            ApprovalState::Denied => say!(
                l,
                "«{m}»: вы отклонили его в ZombieBuddy.",
                "“{m}”: you denied it in ZombieBuddy.",
                "«{m}»: lo denegaste en ZombieBuddy."
            ),
            ApprovalState::Pending if policy == "prompt" => say!(
                l,
                "«{m}»: новый или изменённый JAR. ZombieBuddy попросит подтвердить его запуск.",
                "“{m}”: new or changed JAR. ZombieBuddy will ask you to approve it.",
                "«{m}»: JAR nuevo o cambiado. ZombieBuddy te pedirá aprobarlo."
            ),
            _ => say!(
                l,
                "«{m}»: не одобрен, а этот профиль загружает только одобренные Java-моды.",
                "“{m}”: not approved, and this profile only loads approved Java mods.",
                "«{m}»: sin aprobar, y este perfil solo carga mods Java ya aprobados."
            ),
        },
        Kind::ZbModNotEnabled => say!(
            l,
            "Включены Java-моды, но мода «ZombieBuddy» нет в списке: он не сможет обновляться сам.",
            "Java mods are enabled but the “ZombieBuddy” mod isn’t in the list: it won’t update itself.",
            "Hay mods Java activos y el mod «ZombieBuddy» no está en la lista: no se actualizará solo."
        ),
        Kind::JavaPatchOverlap { methods, replaced } if replaced.is_empty() => {
            let x = methods.join(", ");
            say!(
                l,
                "{ms} патчат одни и те же методы игры ({x}). Обычно они работают цепочкой; если игра вылетит там — это первые подозреваемые.",
                "{ms} patch the same game methods ({x}). They usually chain; if the game crashes there, they are the first suspects.",
                "{ms} parchean los mismos métodos del juego ({x}). Suelen encadenarse; si el juego falla ahí, son los primeros sospechosos."
            )
        }
        Kind::JavaPatchOverlap { replaced, .. } => {
            let x = replaced.join(", ");
            say!(
                l,
                "{ms} оба полностью заменяют один метод игры ({x}). ZombieBuddy допускает только одну замену на метод, поэтому один из модов не сработает.",
                "{ms} both replace the same game method ({x}). ZombieBuddy allows one replacement per method, so one of them won’t work.",
                "{ms} sustituyen el mismo método del juego ({x}). ZombieBuddy solo admite una sustitución por método: uno de los dos no funcionará."
            )
        }
        Kind::SectionOrder { needs, .. } => {
            let shown = h
                .mods
                .iter()
                .take(3)
                .map(|x| quoted(x, l))
                .collect::<Vec<_>>()
                .join(", ");
            let rest = h.mods.len().saturating_sub(3);
            let who = if rest > 0 {
                say!(
                    l,
                    "{shown} и ещё {rest}",
                    "{shown} and {rest} more",
                    "{shown} y {rest} más"
                )
            } else {
                shown
            };
            let needs_it = match (h.mods.len() == 1, l) {
                (true, "ru") => "требует",
                (false, "ru") => "требуют",
                (true, "en") => "needs",
                (false, "en") => "need",
                (true, _) => "necesita",
                (false, _) => "necesitan",
            };
            let q = quoted(needs, l);
            say!(
                l,
                "{who} {needs_it} {q}, который находится в разделе ниже. Игра всё равно загрузит {q} раньше, так что список не отражает реальный порядок.",
                "{who} {needs_it} {q}, which is in a later section. The game loads {q} first anyway, so the list doesn’t show the real order.",
                "{who} {needs_it} {q}, que está en una sección posterior. El juego cargará {q} antes igualmente, así que la lista no enseña el orden real."
            )
        }
        Kind::SectionSoftRule { after, section } => say!(
            l,
            "«{m}» просит загружаться после «{after}», который находится в разделе ниже «{section}». Автосортировка не переносит моды между разделами, поэтому правило не применено.",
            "“{m}” asks to load after “{after}”, which is in the later section “{section}”. The automatic order doesn’t cross sections, so it isn’t applied.",
            "«{m}» pide cargar después de «{after}», que está en la sección posterior «{section}». El orden automático no cruza secciones, así que no se aplica."
        ),
        Kind::MemoryShort { advice, has } => {
            let has =
                pzmm_core::memory::mb_of(has).map_or_else(|| has.clone(), |mb| gb(mb.into(), l));
            let need = gb(f64::from(advice.gb) * 1024.0, l);
            let n = advice.mods;
            let n_ru = count_ru(n, "модом", "модами", "модами");
            match advice.measured_mb.map(|mb| gb(mb, l)) {
                Some(used) => say!(
                    l,
                    "Этот профиль выделяет игре {has} памяти, а нужно около {need}: в последней измеренной сессии игра заняла {used}.",
                    "This profile gives the game {has} of memory and it needs about {need}: in its last measured session the game used {used}.",
                    "Este perfil da al juego {has} de memoria y necesita unos {need}: en la última sesión medida el juego usó {used}."
                ),
                None => say!(
                    l,
                    "Этот профиль выделяет игре {has} памяти. С {n_ru} рекомендуется около {need}. Это примерная оценка.",
                    "This profile gives the game {has} of memory. With {n} mods it should have about {need}. It is an estimate.",
                    "Este perfil da al juego {has} de memoria. Con {n} mods conviene que tenga unos {need}. Es una estimación."
                ),
            }
        }
        Kind::WorkshopGone { .. } => say!(
            l,
            "«{m}» больше нет в Workshop: его удалили или автор скрыл его. Ваша локальная копия продолжит работать, но обновлений не будет, и другие игроки не смогут его скачать.",
            "“{m}” is no longer in the Workshop: it was removed, or its author hid it. Your copy still works, but it will get no updates and nobody else can download it.",
            "«{m}» ya no está en el Workshop: lo han retirado o su autor lo ha ocultado. Tu copia sigue funcionando, pero no recibirá actualizaciones y nadie más podrá descargarlo."
        ),
        Kind::WorkshopLeft { says } => say!(
            l,
            "Автор «{m}» сообщил в Workshop, что мод больше не поддерживается: «{says}».",
            "The author of “{m}” says in the Workshop that it is no longer maintained: “{says}”.",
            "El autor de «{m}» dice en el Workshop que ya no lo mantiene: «{says}»."
        ),
        Kind::LuaBroken { total, .. } => {
            let n = match l {
                "ru" => count_ru(*total, "файл Lua", "файла Lua", "файлов Lua"),
                "en" => count(*total, "Lua file", "Lua files"),
                _ => count(*total, "archivo Lua", "archivos Lua"),
            };
            say!(
                l,
                "Игра не может прочитать {n} мода «{m}», поэтому эта часть мода не работает. Исправить это может только автор.",
                "The game can’t read {n} of “{m}”, so that part of the mod does nothing. Only its author can fix it.",
                "El juego no puede leer {n} de «{m}», así que esa parte del mod no hace nada. Solo puede arreglarlo su autor."
            )
        }
        Kind::JavaCan {
            since: Since::NotBySteam,
            ..
        } => say!(
            l,
            "Файлы «{m}» изменились после того, как вы пометили его безопасным, причём Steam его не обновлял: их изменило что-то другое на вашем ПК. Переустановите мод, если это были не вы.",
            "The files of “{m}” changed after you marked it as fine, and Steam had not updated it: something else on your PC changed them. Reinstall the mod if it wasn’t you.",
            "Los archivos de «{m}» han cambiado desde que lo diste por bueno, y Steam no lo había actualizado: los cambió otra cosa en tu PC. Si no fuiste tú, reinstala el mod."
        ),
        Kind::JavaCan {
            since: Since::Changed,
            ..
        } => say!(
            l,
            "«{m}» отличается от версии, которую вы проверили: мод обновился или использует другие файлы для этой сборки игры. Его Java-код делает вещи, на которые стоит взглянуть.",
            "“{m}” is not what you marked as fine: it was updated, or it uses other files with this version of the game. Its Java code does things worth a look.",
            "«{m}» ya no es lo que diste por bueno: se ha actualizado o usa otros archivos con esta versión del juego. Su código Java hace cosas que conviene mirar."
        ),
        Kind::JavaCan { .. } if called_fine(h) => say!(
            l,
            "Вы пометили Java-код «{m}» как проверенный. Что он может делать:",
            "You marked the Java code of “{m}” as fine. What it can do:",
            "Diste por bueno el código Java de «{m}». Lo que puede hacer:"
        ),
        Kind::JavaCan { .. } if h.severity == Severity::Detail => say!(
            l,
            "Что может делать Java-код «{m}»:",
            "What the Java code of “{m}” can do:",
            "Lo que puede hacer el código Java de «{m}»:"
        ),
        Kind::JavaCan { .. } => say!(
            l,
            "Java-код «{m}» использует возможности, на которые стоит обратить внимание. Это не обязательно плохо: многим полезным модам они нужны.",
            "The Java code of “{m}” does things worth a look. That doesn’t make it bad: some good mods need them.",
            "El código Java de «{m}» hace cosas que conviene mirar. Eso no significa que sea malo: hay mods buenos que las necesitan."
        ),
        Kind::ModifiedInstall { detail } => {
            let d = error_inside(detail, l);
            say!(
                l,
                "Установка игры изменена: {d}.",
                "Game installation modified: {d}.",
                "Instalación del juego modificada: {d}."
            )
        }
    }
}

fn overridden(h: &Finding, pairs: &[Pair], ms: &str, l: &str) -> String {
    let real: usize = pairs.iter().map(|p| p.total).sum();
    let lost: usize = pairs.iter().map(|p| p.total_lost).sum();
    if h.severity == Severity::Warning && lost > 0 {
        let n = match l {
            "ru" => count_ru(
                lost,
                "объект скрипта остальных так и не определяется",
                "объекта скрипта остальных так и не определяются",
                "объектов скрипта остальных так и не определяются",
            ),
            "en" => count(
                lost,
                "script object of the others is",
                "script objects of the others are",
            ),
            _ => count(
                lost,
                "objeto de script de los demás no llega",
                "objetos de script de los demás no llegan",
            ),
        };
        return say!(
            l,
            "{ms} содержат файлы скриптов с одинаковыми именами: игра читает только последний, и {n}. Изменение порядка загрузки это не исправит.",
            "{ms} bring script files with the same name: the game reads only the last one, and {n} never defined. Changing the order doesn’t fix it.",
            "{ms} traen archivos de script con el mismo nombre: el juego solo lee el del último y {n} a existir. Cambiar el orden no lo arregla."
        );
    }
    if h.severity == Severity::Warning {
        return say!(
            l,
            "{ms} содержат разные файлы по одним и тем же путям ({real}); побеждает мод, который загружается позже.",
            "{ms} have different files in the same paths ({real}); the one that loads later wins.",
            "{ms} tienen archivos distintos en las mismas rutas ({real}); gana el que carga después."
        );
    }
    let any = |f: &dyn Fn(&Pair) -> bool| pairs.iter().any(f);
    let reasons: Vec<&str> = [
        (
            any(&|p| p.identical > 0),
            "одинаковые файлы",
            "identical files",
            "archivos idénticos",
        ),
        (
            any(&|p| p.total_not_load > 0),
            "файлы, которые игра не загружает",
            "files the game doesn’t load",
            "archivos que el juego no carga",
        ),
        (
            any(&|p| p.total > 0 && p.related),
            "связаны намеренно",
            "related on purpose",
            "relacionados a propósito",
        ),
        (
            any(&|p| p.total > 0 && !p.related && p.accepted),
            "вы оставили как есть",
            "you kept it this way",
            "lo diste por bueno",
        ),
    ]
    .iter()
    .filter(|r| r.0)
    .map(|r| match l {
        "ru" => r.1,
        "en" => r.2,
        _ => r.3,
    })
    .collect();
    let list = reasons.join(", ");
    say!(
        l,
        "{ms} используют общие пути файлов, но выбирать нечего ({list}).",
        "{ms} share file paths, but there’s nothing to choose ({list}).",
        "{ms} comparten rutas de archivo, pero no hay nada que elegir ({list})."
    )
}

fn lua_replaced(h: &Finding, l: &str) -> String {
    let Kind::LuaGlobalReplaced {
        wins,
        functions,
        total,
        related,
        accepted,
        movable,
    } = &h.kind
    else {
        return String::new();
    };
    let winner = wins.as_ref().map_or_else(
        || say!(l, "файл игры", "a game file", "un archivo del juego"),
        |w| quoted(w, l),
    );
    let mut losers: Vec<String> = Vec::new();
    for x in functions.iter().flat_map(|f| &f.lost) {
        let q = quoted(&x.mod_id, l);
        if !losers.contains(&q) {
            losers.push(q);
        }
    }
    let losers = losers.join(", ");
    let how = if *related {
        say!(
            l,
            " Один требует другой: скорее всего это намеренный патч.",
            " One requires the other: most likely a patch on purpose.",
            " Uno requiere al otro: seguramente es un parche a propósito."
        )
    } else if *accepted {
        say!(
            l,
            " Вы оставили как есть.",
            " You kept it this way.",
            " Lo diste por bueno."
        )
    } else if *movable {
        say!(
            l,
            " Если загрузить другой мод позже, победит он.",
            " Loading one of the others after it makes that one win instead.",
            " Si cargas otro después, mandará ese en su lugar."
        )
    } else {
        say!(
            l,
            " Один из файлов полностью заменяет другой: перестановка модов не изменит победителя.",
            " One of these files replaces another’s, so it runs in that file’s place: changing the order does not change who wins.",
            " Uno de estos archivos sustituye a otro y se ejecuta en su sitio: cambiar el orden no cambia quién manda."
        )
    };
    let one = *total == 1;
    match l {
        "ru" => {
            let n = count_ru(
                *total,
                "глобальную функцию Lua",
                "глобальные функции Lua",
                "глобальных функций Lua",
            );
            let (whole, it) = if one {
                ("полностью заменяет её", "неё")
            } else {
                ("полностью заменяет их", "них")
            };
            format!(
                "Несколько модов определяют {n}. Версия из {winner} выполняется последней и {whole}, поэтому код {losers} для {it} никогда не запускается.{how}"
            )
        }
        "en" => {
            let (n, it) = (
                count(*total, "global Lua function", "global Lua functions"),
                if one { "it" } else { "them" },
            );
            format!(
                "Several mods define {n}. The definition of {winner} runs last and replaces {it} whole, so the code of {losers} for {it} never runs.{how}"
            )
        }
        _ => {
            let n = count(*total, "función Lua global", "funciones Lua globales");
            let (whole, it) = if one {
                ("la sustituye entera", "ella")
            } else {
                ("las sustituye enteras", "ellas")
            };
            format!(
                "Varios mods definen {n}. La de {winner} se ejecuta la última y {whole}, así que el código de {losers} para {it} no se ejecuta.{how}"
            )
        }
    }
}

fn script_redefined(h: &Finding, ms: &str, l: &str) -> String {
    let Kind::ScriptRedefined {
        wins,
        objects,
        total,
        identical,
        properties,
        related,
        accepted,
    } = &h.kind
    else {
        return String::new();
    };
    if *total == 0 {
        let n = match l {
            "ru" => count_ru(
                *identical,
                "одинаковый объект скрипта",
                "одинаковых объекта скрипта",
                "одинаковых объектов скрипта",
            ),
            "en" => count(
                *identical,
                "identical script object",
                "identical script objects",
            ),
            _ => count(
                *identical,
                "objeto de script idéntico",
                "objetos de script idénticos",
            ),
        };
        return say!(
            l,
            "{ms} определяют {n}: не имеет значения, какой победит.",
            "{ms} define {n}: it doesn’t matter which one wins.",
            "{ms} definen {n}: da igual cuál mande."
        );
    }
    let same = match (*identical, l) {
        (0, _) => String::new(),
        (1, "ru") => " Ещё 1 совпадает.".into(),
        (n, "ru") => format!(" Ещё {n} совпадают."),
        (n, "en") => format!(" {} identical.", count(n, "more is", "more are")),
        (1, _) => " Otro es idéntico.".into(),
        (n, _) => format!(" Otros {n} son idénticos."),
    };
    let names = properties.join(", ");
    let props = if properties.is_empty() {
        String::new()
    } else {
        say!(
            l,
            " Изменяются: {names}.",
            " Changes: {names}.",
            " Cambian: {names}."
        )
    };
    let list = objects.join(", ") + if *total > objects.len() { ", …" } else { "" };
    let why = if *related {
        say!(
            l,
            " Один требует другой: скорее всего так задумано.",
            " One requires the other: likely on purpose.",
            " Uno requiere al otro: seguramente es a propósito."
        )
    } else if *accepted {
        say!(
            l,
            " Вы оставили как есть.",
            " You kept it this way.",
            " Lo diste por bueno."
        )
    } else {
        String::new()
    };
    let n = match l {
        "ru" => count_ru(
            *total,
            "объект скрипта",
            "объекта скрипта",
            "объектов скрипта",
        ),
        "en" => count(*total, "script object", "script objects"),
        _ => count(*total, "objeto de script", "objetos de script"),
    };
    say!(
        l,
        "{ms} определяют {n} с одним именем и разным содержимым ({list}). Свойства «{wins}» побеждают, потому что его файл идёт позже по имени; порядок модов на это не влияет.{props}{same}{why}",
        "{ms} define {n} with the same name and different content ({list}). “{wins}”’s properties win because its file comes later by name; the mod order doesn’t change it.{props}{same}{why}",
        "{ms} definen {n} con el mismo nombre y distinto contenido ({list}). Mandan las propiedades de «{wins}» porque su archivo va después por nombre; el orden de mods no lo cambia.{props}{same}{why}"
    )
}
