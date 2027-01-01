use pzmm_core::plural::{PluralForm, form, parse_count};

#[derive(Debug)]
pub enum Part {
    Text(&'static str),
    Any,
    Least,
    AnyOrNone,
    JarOrDll,
    Word,
    #[allow(dead_code)]
    OneOf(&'static [&'static str]),
}

#[allow(dead_code)]
mod generated {
    use super::Part;
    include!(concat!(env!("OUT_DIR"), "/texts.rs"));
}

pub use generated::{EN, ERRORS, ES, RU, VERSION};

fn table(language: &str) -> &'static [(&'static str, &'static str)] {
    match language {
        "ru" => RU,
        "en" => EN,
        _ => ES,
    }
}

fn find(list: &'static [(&str, &str)], key: &str) -> Option<&'static str> {
    list.binary_search_by(|(k, _)| (*k).cmp(key))
        .ok()
        .map(|i| list[i].1)
}

pub fn text(key: &str, language: &str) -> String {
    let list = table(language);
    let linux = cfg!(target_os = "linux").then(|| format!("{key}@linux"));
    linux
        .and_then(|k| find(list, &k))
        .or_else(|| find(list, key))
        .or_else(|| find(EN, key))
        .or_else(|| find(ES, key))
        .unwrap_or(key)
        .to_string()
}

fn placeholders_satisfied(tpl: &str, values: &[(&str, &str)]) -> bool {
    let mut rest = tpl;
    while let Some(i) = rest.find('{') {
        rest = &rest[i + 1..];
        let Some(j) = rest.find('}') else { break };
        let name = &rest[..j];
        if !name.is_empty()
            && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
            && !values.iter().any(|(k, _)| *k == name)
        {
            return false;
        }
        rest = &rest[j + 1..];
    }
    true
}

pub fn fill(key: &str, language: &str, values: &[(&str, &str)]) -> String {
    let list = table(language);
    let chosen = (key != "ws.page")
        .then(|| {
            values
                .iter()
                .find(|(k, _)| *k == "n")
                .and_then(|(_, v)| parse_count(v))
                .and_then(|n| match form(n, language) {
                    PluralForm::One => {
                        let k = format!("{key}_one");
                        find(list, &k)
                            .filter(|tpl| {
                                (n == 1 || tpl.contains("{n}"))
                                    && placeholders_satisfied(tpl, values)
                            })
                            .map(|_| k)
                    }
                    PluralForm::Few => {
                        let k = format!("{key}_few");
                        find(list, &k)
                            .filter(|tpl| placeholders_satisfied(tpl, values))
                            .map(|_| k)
                    }
                    PluralForm::Many => None,
                })
        })
        .flatten();
    let mut s = text(chosen.as_deref().unwrap_or(key), language);
    for (k, v) in values {
        s = s.replace(&format!("{{{k}}}"), v);
    }
    s
}

pub fn percent(n: impl std::fmt::Display, language: &str) -> String {
    let space = if language == "es" { " " } else { "" };
    format!("{n}{space}%")
}

pub fn error(message: &str, language: &str) -> String {
    let s = error_inside(message, language);
    let word = s.split(' ').next().unwrap_or_default();
    match word.chars().next() {
        Some(c) if word.len() < s.len() && word.chars().all(char::is_lowercase) => {
            c.to_uppercase().collect::<String>() + &s[c.len_utf8()..]
        }
        _ => s,
    }
}

pub fn error_inside(message: &str, language: &str) -> String {
    if language == "es" {
        return message.to_string();
    }
    for (parts, en, ru) in ERRORS {
        if let Some(found) = matches(parts, message) {
            let mut s = if language == "ru" { *ru } else { *en }.to_string();
            for (i, x) in found.iter().enumerate() {
                s = s.replace(&format!("${}", i + 1), &error_inside(x, language));
            }
            return s;
        }
    }
    message.to_string()
}

fn matches<'a>(parts: &[Part], s: &'a str) -> Option<Vec<&'a str>> {
    let Some((first, rest)) = parts.split_first() else {
        return s.is_empty().then(Vec::new);
    };
    let ends: Vec<usize> = s.char_indices().map(|(i, _)| i).chain([s.len()]).collect();
    let take = |i: usize, ok: &dyn Fn(&str) -> bool| {
        let taken = &s[..i];
        let mut found = if ok(taken) {
            matches(rest, &s[i..])?
        } else {
            return None;
        };
        found.insert(0, taken);
        Some(found)
    };
    let longest = |ok: &dyn Fn(&str) -> bool| ends.iter().rev().find_map(|i| take(*i, ok));
    match first {
        Part::Text(t) => matches(rest, s.strip_prefix(t)?),
        Part::Any => longest(&|x| !x.is_empty()),
        Part::Least => ends.iter().find_map(|i| take(*i, &|x| !x.is_empty())),
        Part::JarOrDll => longest(&|x| {
            x.chars()
                .all(|c| c.is_alphanumeric() || c == '_' || c == '.')
                && x.len() > 4
                && (x.ends_with(".jar") || x.ends_with(".dll"))
        }),
        Part::AnyOrNone => longest(&|_| true),
        Part::Word => longest(&|x| !x.is_empty() && !x.contains(char::is_whitespace)),
        Part::OneOf(list) => longest(&|x| list.contains(&x)),
    }
}

pub fn size(bytes: u64, language: &str) -> String {
    let short = |x: f64| {
        let s = format!("{x:.1}");
        let s = s.strip_suffix(".0").unwrap_or(&s).to_string();
        if language == "en" {
            s
        } else {
            s.replace('.', ",")
        }
    };
    let (gb, mb, kb) = if language == "ru" {
        ("ГБ", "МБ", "КБ")
    } else {
        ("GB", "MB", "KB")
    };
    const MB: f64 = 1024.0 * 1024.0;
    let b = bytes as f64;
    if b >= MB * 1024.0 {
        format!("{} {gb}", short(b / MB / 1024.0))
    } else if b >= MB {
        format!("{} {mb}", short(b / MB))
    } else {
        format!("{} {kb}", (b / 1024.0).round().max(1.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ru_translations_and_plurals_work() {
        assert_eq!(text("nav.settings", "ru"), "Настройки");
        assert_eq!(text("nav.settings", "en"), "Settings");
        assert_eq!(text("nav.settings", "es"), "Ajustes");
        assert_eq!(fill("import.mods", "ru", &[("n", "1")]), "1 мод");
        assert_eq!(fill("import.mods", "ru", &[("n", "2")]), "2 мода");
        assert_eq!(fill("import.mods", "ru", &[("n", "5")]), "5 модов");
        assert_eq!(fill("import.mods", "ru", &[("n", "11")]), "11 модов");
        assert_eq!(fill("import.mods", "ru", &[("n", "21")]), "21 мод");
        assert_eq!(fill("import.mods", "ru", &[("n", "22")]), "22 мода");
        assert_eq!(fill("import.mods", "ru", &[("n", "25")]), "25 модов");
    }

    #[test]
    fn ru_error_translation_and_size_work() {
        assert_eq!(
            error("no existe ese perfil", "ru"),
            "Такого профиля не существует"
        );
        assert_eq!(error("no existe ese perfil", "en"), "That profile does not exist");
        assert_eq!(size(1536 * 1024, "ru"), "1,5 МБ");
        assert_eq!(size(1536 * 1024, "en"), "1.5 MB");
    }
}
