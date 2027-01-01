use pzmm_core::platform::local_time;
use pzmm_core::plural::pick_ru;

use crate::texts::text;

pub fn ago(then: Option<i64>, now: i64, language: &str) -> String {
    let Some(then) = then.filter(|t| *t != 0) else {
        return text("home.never", language);
    };
    let d = (now - then) as f64;
    let (n, unit) = match d {
        d if d < 60.0 => {
            return match language {
                "ru" => "сейчас",
                "en" => "now",
                _ => "ahora",
            }
            .into();
        }
        d if d < 3600.0 => ((d / 60.0).round(), 0),
        d if d < 86_400.0 => ((d / 3600.0).round(), 1),
        d if d < 86_400.0 * 30.0 => ((d / 86_400.0).round(), 2),
        d => ((d / (86_400.0 * 30.0)).round(), 3),
    };
    let n = n as i64;
    match language {
        "ru" => match (unit, n) {
            (2, 1) => "вчера".into(),
            (2, 2) => "позавчера".into(),
            (3, 1) => "в прошлом месяце".into(),
            _ => {
                let forms = [
                    ("минуту", "минуты", "минут"),
                    ("час", "часа", "часов"),
                    ("день", "дня", "дней"),
                    ("месяц", "месяца", "месяцев"),
                ][unit];
                let w = pick_ru(n.unsigned_abs(), forms.0, forms.1, forms.2);
                format!("{n} {w} назад")
            }
        },
        "en" => match (unit, n) {
            (2, 1) => "yesterday".into(),
            (3, 1) => "last month".into(),
            _ => format!(
                "{n} {}{} ago",
                ["minute", "hour", "day", "month"][unit],
                if n == 1 { "" } else { "s" }
            ),
        },
        _ => match (unit, n) {
            (2, 1) => "ayer".into(),
            (2, 2) => "anteayer".into(),
            (3, 1) => "el mes pasado".into(),
            _ => format!(
                "hace {n} {}",
                if n == 1 {
                    ["minuto", "hora", "día", "mes"][unit]
                } else {
                    ["minutos", "horas", "días", "meses"][unit]
                }
            ),
        },
    }
}

pub fn day(seconds: i64, language: &str) -> String {
    let Some([y, m, d, ..]) = local_time(seconds) else {
        return String::new();
    };
    let m = usize::from(m.clamp(1, 12)) - 1;
    match language {
        "ru" => format!(
            "{d} {} {y}",
            [
                "янв", "фев", "мар", "апр", "мая", "июн", "июл", "авг", "сен", "окт", "ноя", "дек"
            ][m]
        ),
        "en" => format!(
            "{} {d}, {y}",
            [
                "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"
            ][m]
        ),
        _ => format!(
            "{d} {} {y}",
            [
                "ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sept", "oct", "nov", "dic"
            ][m]
        ),
    }
}

#[allow(dead_code)]
pub fn short_day(utc: &str, language: &str) -> Option<String> {
    let n = |r: std::ops::Range<usize>| utc.get(r)?.parse::<i64>().ok();
    let (y, m, d) = (n(0..4)?, n(5..7)?, n(8..10)?);
    let (y, m) = if m > 2 { (y, m - 3) } else { (y - 1, m + 9) };
    let days = y * 365 + y / 4 - y / 100 + y / 400 + (153 * m + 2) / 5 + d - 1 - 719_468;
    let [y, m, d, ..] =
        local_time(days * 86_400 + n(11..13)? * 3600 + n(14..16)? * 60 + n(17..19)?)?;
    Some(match language {
        "ru" => format!("{d:02}.{m:02}.{y}"),
        "en" => format!("{m}/{d}/{y}"),
        _ => format!("{d}/{m}/{y}"),
    })
}

pub fn moment(seconds: i64, language: &str) -> String {
    let Some([y, m, d, h, min, s]) = local_time(seconds) else {
        return String::new();
    };
    match language {
        "ru" => format!("{d:02}.{m:02}.{y}, {h:02}:{min:02}:{s:02}"),
        "en" => {
            let half = if h < 12 { "AM" } else { "PM" };
            format!("{m}/{d}/{y}, {}:{min:02}:{s:02} {half}", (h + 11) % 12 + 1)
        }
        _ => format!("{d}/{m}/{y}, {h}:{min:02}:{s:02}"),
    }
}

pub fn stamp(seconds: i64, language: &str) -> String {
    let Some([.., h, min, _]) = local_time(seconds) else {
        return String::new();
    };
    let day = day(seconds, language);
    match language {
        "ru" => format!("{day}, {h:02}:{min:02}"),
        "en" => format!(
            "{day}, {}:{min:02} {}",
            (h + 11) % 12 + 1,
            if h < 12 { "AM" } else { "PM" }
        ),
        _ => format!("{day}, {h}:{min:02}"),
    }
}

pub fn compact(n: u64, language: &str) -> String {
    let en = language == "en";
    let short = |x: f64| {
        let t = format!("{x:.1}");
        let t = t.trim_end_matches('0').trim_end_matches('.').to_string();
        if en { t } else { t.replace('.', ",") }
    };
    match n {
        0..1000 => n.to_string(),
        1000..999_950 => format!(
            "{}{}",
            short(n as f64 / 1e3),
            match language {
                "ru" => "\u{a0}тыс.",
                "en" => "K",
                _ => "\u{a0}mil",
            }
        ),
        _ => format!(
            "{}{}",
            short(n as f64 / 1e6),
            match language {
                "ru" => "\u{a0}млн",
                "en" => "M",
                _ => "\u{a0}M",
            }
        ),
    }
}

pub fn stamp_short(seconds: i64, language: &str) -> String {
    let Some([y, m, d, h, min, _]) = local_time(seconds) else {
        return String::new();
    };
    let y = y % 100;
    match language {
        "ru" => format!("{d:02}.{m:02}.{y:02}, {h:02}:{min:02}"),
        "en" => format!(
            "{m}/{d}/{y:02}, {}:{min:02} {}",
            (h + 11) % 12 + 1,
            if h < 12 { "AM" } else { "PM" }
        ),
        _ => format!("{d}/{m}/{y:02}, {h}:{min:02}"),
    }
}

pub fn fixed(v: f64, digits: usize, language: &str) -> String {
    let unit = 10u64.pow(digits as u32);
    let whole = (v.max(0.0) * unit as f64).round() as u64;
    let int = thousands(whole / unit, language);
    if digits == 0 {
        int
    } else {
        format!(
            "{int}{}{:0digits$}",
            if language == "en" { '.' } else { ',' },
            whole % unit
        )
    }
}

pub fn thousands(n: u64, language: &str) -> String {
    let s = n.to_string();
    if language == "es" && s.len() < 5 {
        return s;
    }
    let sep = match language {
        "ru" => '\u{a0}',
        "en" => ',',
        _ => '.',
    };
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(sep);
        }
        out.push(c);
    }
    out
}

pub fn decimal(v: f64, digits: usize, language: &str) -> String {
    let unit = 10f64.powi(digits as i32);
    let whole = (v * unit).round() as u64;
    let (int, rest) = (whole / unit as u64, whole % unit as u64);
    let mut out = thousands(int, language);
    if rest > 0 {
        let rest = format!("{rest:0digits$}");
        out.push(if language == "en" { '.' } else { ',' });
        out.push_str(rest.trim_end_matches('0'));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn russian_relative_time_and_compact_numbers() {
        let now = 1_700_000_000;
        assert_eq!(ago(Some(now - 10), now, "ru"), "сейчас");
        assert_eq!(ago(Some(now - 60), now, "ru"), "1 минуту назад");
        assert_eq!(ago(Some(now - 120), now, "ru"), "2 минуты назад");
        assert_eq!(ago(Some(now - 300), now, "ru"), "5 минут назад");
        assert_eq!(ago(Some(now - 86_400), now, "ru"), "вчера");
        assert_eq!(ago(Some(now - 2 * 86_400), now, "ru"), "позавчера");
        assert_eq!(ago(Some(now - 3 * 86_400), now, "ru"), "3 дня назад");
        assert_eq!(ago(Some(now - 5 * 86_400), now, "ru"), "5 дней назад");
        assert_eq!(compact(12_500, "ru"), "12,5\u{a0}тыс.");
        assert_eq!(compact(1_400_000, "ru"), "1,4\u{a0}млн");
    }
}
