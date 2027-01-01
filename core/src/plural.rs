#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PluralForm {
    One,
    Few,
    Many,
}

/// Returns the grammatical plural category for `n` in `language`.
///
/// - `"ru"`: Slavic 3-form rules (`1 мод`, `2 мода`, `5 модов`, `11 модов`, `21 мод`, `22 мода`).
/// - `"en"`, `"es"`, and other languages: 2-form rules (`1` -> `One`, otherwise `Many`).
pub fn form(n: u64, language: &str) -> PluralForm {
    if language == "ru" {
        let m100 = n % 100;
        let m10 = n % 10;
        if m10 == 1 && m100 != 11 {
            PluralForm::One
        } else if (2..=4).contains(&m10) && !(12..=14).contains(&m100) {
            PluralForm::Few
        } else {
            PluralForm::Many
        }
    } else if n == 1 {
        PluralForm::One
    } else {
        PluralForm::Many
    }
}

/// Picks the Russian word form for `n` (1 -> `one`, 2..4 -> `few`, 0/5..20 -> `many`).
pub fn pick_ru<'a>(n: u64, one: &'a str, few: &'a str, many: &'a str) -> &'a str {
    match form(n, "ru") {
        PluralForm::One => one,
        PluralForm::Few => few,
        PluralForm::Many => many,
    }
}

/// Parses an integer count from a formatted string (ignoring spaces, NBSP, commas, dots, minus).
pub fn parse_count(value: &str) -> Option<u64> {
    let digits: String = value
        .trim()
        .chars()
        .filter(|c| c.is_ascii_digit())
        .collect();
    if digits.is_empty() {
        return None;
    }
    // Only treat as integer count when the original string has no non-separator letters/decimals
    // like "1.5" or "2,5".
    if value.contains('.') || value.contains(',') {
        let sep = if value.contains(',') { ',' } else { '.' };
        let parts: Vec<&str> = value.trim().split(sep).collect();
        // Thousand-grouped integers have 3-digit trailing groups (e.g. "1,000" or "1.200").
        let looks_grouped = parts.len() >= 2
            && parts[0].chars().all(|c| c.is_ascii_digit())
            && parts[1..].iter().all(|p| p.len() == 3 && p.chars().all(|c| c.is_ascii_digit()));
        if !looks_grouped {
            return None;
        }
    }
    if value
        .chars()
        .any(|c| !c.is_ascii_digit() && !matches!(c, ' ' | '\u{a0}' | ',' | '.' | '-'))
    {
        return None;
    }
    digits.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn russian_plural_forms() {
        for n in [1, 21, 31, 101, 121, 1001] {
            assert_eq!(form(n, "ru"), PluralForm::One, "n={n}");
            assert_eq!(pick_ru(n, "мод", "мода", "модов"), "мод");
        }
        for n in [2, 3, 4, 22, 23, 24, 102, 104, 122] {
            assert_eq!(form(n, "ru"), PluralForm::Few, "n={n}");
            assert_eq!(pick_ru(n, "мод", "мода", "модов"), "мода");
        }
        for n in [0, 5, 6, 10, 11, 12, 13, 14, 15, 20, 25, 111, 112, 113, 114] {
            assert_eq!(form(n, "ru"), PluralForm::Many, "n={n}");
            assert_eq!(pick_ru(n, "мод", "мода", "модов"), "модов");
        }
    }

    #[test]
    fn english_and_spanish_plural_forms() {
        for lang in ["en", "es"] {
            assert_eq!(form(1, lang), PluralForm::One);
            for n in [0, 2, 5, 11, 21, 22] {
                assert_eq!(form(n, lang), PluralForm::Many, "lang={lang} n={n}");
            }
        }
    }

    #[test]
    fn parse_count_handles_plain_and_grouped_numbers() {
        assert_eq!(parse_count("1"), Some(1));
        assert_eq!(parse_count("22"), Some(22));
        assert_eq!(parse_count("1,001"), Some(1001));
        assert_eq!(parse_count("1\u{a0}002"), Some(1002));
        assert_eq!(parse_count("1.5"), None);
        assert_eq!(parse_count("2,5"), None);
        assert_eq!(parse_count("abc"), None);
    }
}
