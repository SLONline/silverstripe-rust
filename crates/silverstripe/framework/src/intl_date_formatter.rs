//! PHP intl `IntlDateFormatter` (ICU SimpleDateFormat) – the parts used by DateField, TimeField and
//! DatetimeField: patterns of the generated locale data, format() and parse() (lenient or strict).
//!
//! Timezones are not converted: the formatter always works in the server timezone (UTC in this project).

use chrono::{Datelike, Duration, NaiveDate, NaiveDateTime};

use crate::view::dbfield::icu_format_with;
use crate::view::i18n::{locale_data, LocaleData};

/// IntlDateFormatter::FULL … SHORT, NONE
pub const FULL: i64 = 0;
/// `IntlDateFormatter::LONG`.
pub const LONG: i64 = 1;
/// `IntlDateFormatter::MEDIUM`.
pub const MEDIUM: i64 = 2;
/// `IntlDateFormatter::SHORT`.
pub const SHORT: i64 = 3;
/// `IntlDateFormatter::NONE`: no date or no time part.
pub const NONE: i64 = -1;

/// PHP intl `IntlDateFormatter`: a locale and an ICU pattern used to format and parse dates.
pub struct IntlDateFormatter {
    /// The locale whose generated data (month names, …) is used.
    pub locale: String,
    /// The ICU (SimpleDateFormat) pattern.
    pub pattern: String,
    /// Whether `parse()` is lenient (the default, like PHP) or strict.
    pub lenient: bool,
}

/// the SHORT time pattern of a locale (its MEDIUM time pattern without seconds)
fn time_short(ld: &LocaleData) -> String {
    ld.time_medium.replace(":ss", "").replace(".ss", "")
}

/// the pattern ICU builds for a date / time style pair
pub fn style_pattern(ld: &LocaleData, date_type: i64, time_type: i64) -> String {
    let time = |t: i64| if t == SHORT { time_short(ld) } else { ld.time_medium.to_string() };
    match (date_type, time_type) {
        (NONE, NONE) => String::new(),
        (NONE, t) => time(t),
        (d, NONE) => ld.date[d.clamp(0, 3) as usize].to_string(),
        (d, t) => {
            let dt = ld.datetime[d.clamp(0, 3) as usize];
            if t == SHORT { dt.to_string() } else { dt.replace(&time_short(ld), &time(t)) }
        }
    }
}

impl IntlDateFormatter {
    /// IntlDateFormatter::create($locale, $dateType, $timeType) (lenient by default)
    pub fn create(locale: &str, date_type: i64, time_type: i64) -> IntlDateFormatter {
        IntlDateFormatter { locale: locale.into(), pattern: style_pattern(locale_data(locale), date_type, time_type), lenient: true }
    }

    /// `IntlDateFormatter::setPattern()`.
    pub fn set_pattern(&mut self, pattern: &str) {
        self.pattern = pattern.into();
    }

    /// `IntlDateFormatter::setLenient()`.
    pub fn set_lenient(&mut self, lenient: bool) {
        self.lenient = lenient;
    }

    /// IntlDateFormatter::format()
    pub fn format(&self, d: &NaiveDateTime) -> String {
        icu_format_with(d, &self.pattern, locale_data(&self.locale))
    }

    /// IntlDateFormatter::parse(): leading whitespace and trailing text are ignored; `None` = false
    pub fn parse(&self, s: &str) -> Option<NaiveDateTime> {
        parse(&self.pattern, s, self.lenient, locale_data(&self.locale))
    }
}

enum Token {
    Field(char, usize),
    Literal(String),
}

fn tokenize(pat: &str) -> Vec<Token> {
    let chars: Vec<char> = pat.chars().collect();
    let mut out: Vec<Token> = vec![];
    let mut lit = String::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '\'' {
            if chars.get(i + 1) == Some(&'\'') {
                lit.push('\'');
                i += 2;
                continue;
            }
            i += 1;
            while i < chars.len() {
                if chars[i] == '\'' {
                    if chars.get(i + 1) == Some(&'\'') {
                        lit.push('\'');
                        i += 2;
                        continue;
                    }
                    break;
                }
                lit.push(chars[i]);
                i += 1;
            }
            i += 1;
            continue;
        }
        if c.is_ascii_alphabetic() {
            if !lit.is_empty() {
                out.push(Token::Literal(std::mem::take(&mut lit)));
            }
            let mut n = 1;
            while i + n < chars.len() && chars[i + n] == c {
                n += 1;
            }
            out.push(Token::Field(c, n));
            i += n;
            continue;
        }
        lit.push(c);
        i += 1;
    }
    if !lit.is_empty() {
        out.push(Token::Literal(lit));
    }
    out
}

/// a case-insensitive match of the longest of `names` at the start of `s`: (index, matched length)
fn match_name(s: &str, names: &[&str]) -> Option<(usize, usize)> {
    let lower = s.to_lowercase();
    names
        .iter()
        .enumerate()
        .filter(|(_, n)| !n.is_empty() && lower.starts_with(&n.to_lowercase()))
        .max_by_key(|(_, n)| n.len())
        .map(|(i, n)| (i, n.len()))
}

fn parse(pat: &str, s: &str, lenient: bool, ld: &LocaleData) -> Option<NaiveDateTime> {
    let tokens = tokenize(pat);
    let mut rest = s.trim_start();
    let (mut year, mut year_digits, mut month, mut day) = (1970i64, 0usize, 1i64, 1i64);
    let (mut hour, mut minute, mut second) = (0i64, 0i64, 0i64);
    let mut pm: Option<bool> = None;
    let mut hour12 = false;
    for t in &tokens {
        match t {
            Token::Literal(lit) => {
                if lenient {
                    rest = rest.trim_start();
                }
                for lc in lit.chars() {
                    let next = rest.chars().next();
                    if lc.is_whitespace() {
                        // pattern whitespace matches any run of whitespace (required when strict)
                        let trimmed = rest.trim_start();
                        if !lenient && trimmed.len() == rest.len() {
                            return None;
                        }
                        rest = trimmed;
                    } else if next == Some(lc) {
                        rest = &rest[lc.len_utf8()..];
                    } else if lenient {
                        // a different punctuation character is accepted, missing literal text is skipped
                        if let Some(n) = next.filter(|n| !n.is_alphanumeric() && !n.is_whitespace()) {
                            rest = &rest[n.len_utf8()..];
                        }
                    } else {
                        return None;
                    }
                }
            }
            Token::Field(c, n) => {
                if lenient {
                    rest = rest.trim_start();
                }
                // lenient: a month name for a numeric month field, a number for a month name field
                let alpha_next = rest.chars().next().is_some_and(char::is_alphabetic);
                let month_name = matches!(c, 'M' | 'L') && if lenient { alpha_next } else { *n >= 3 };
                // lenient: punctuation before a number is skipped (`5/3/2024` with `d. M. y`)
                if lenient && !month_name && !matches!(c, 'E' | 'c' | 'e' | 'a') {
                    rest = rest.trim_start_matches(|ch: char| !ch.is_alphanumeric());
                }
                match c {
                    'M' | 'L' if month_name => {
                        let wide = match_name(rest, &ld.month_wide).or_else(|| match_name(rest, &ld.month_wide_sa));
                        let abbr = match_name(rest, &ld.month_abbr).or_else(|| match_name(rest, &ld.month_abbr_sa));
                        let (i, len) = match (wide, abbr) {
                            (Some(w), Some(a)) => if w.1 >= a.1 { w } else { a },
                            (w, a) => w.or(a)?,
                        };
                        month = i as i64 + 1;
                        rest = &rest[len..];
                    }
                    'E' | 'c' | 'e' if *n >= 3 || *c == 'E' => {
                        let (_, len) = match_name(rest, &ld.day_wide).or_else(|| match_name(rest, &ld.day_abbr))?;
                        rest = &rest[len..];
                    }
                    'a' => {
                        let (i, len) = match_name(rest, &ld.ampm).or_else(|| {
                            let first = rest.chars().next()?.to_lowercase().next()?;
                            ld.ampm.iter().position(|a| a.chars().next().and_then(|c| c.to_lowercase().next()) == Some(first)).map(|i| (i, 1))
                        })?;
                        pm = Some(i == 1);
                        rest = &rest[len..];
                    }
                    _ => {
                        let len = rest.bytes().take_while(u8::is_ascii_digit).count();
                        if len == 0 {
                            return None;
                        }
                        let v: i64 = rest[..len].parse().ok()?;
                        rest = &rest[len..];
                        match c {
                            'y' | 'Y' | 'u' => {
                                year = v;
                                // a two digit year is adjusted for `y` and `yy` only
                                year_digits = if *n <= 2 { len } else { 0 };
                            }
                            'M' | 'L' => month = v,
                            'd' => day = v,
                            'H' => hour = v,
                            'k' => hour = if v == 24 { 0 } else { v },
                            'h' => {
                                hour = if v == 12 { 0 } else { v };
                                hour12 = true;
                            }
                            'K' => {
                                hour = v;
                                hour12 = true;
                            }
                            'm' => minute = v,
                            's' => second = v,
                            _ => {}
                        }
                        let (lo, hi) = match c {
                            'M' | 'L' => (1, 12),
                            'd' => (1, 31),
                            'H' => (0, 23),
                            'k' => (1, 24),
                            'h' => (0, 12),
                            'K' => (0, 11),
                            'm' | 's' => (0, 59),
                            _ => (i64::MIN, i64::MAX),
                        };
                        if !lenient && !(lo..=hi).contains(&v) {
                            return None;
                        }
                        if lenient && matches!(c, 'H' | 'k' | 'h' | 'K') && v > 24 {
                            return None;
                        }
                    }
                }
            }
        }
    }
    if year_digits == 2 {
        // two digit years: the window of 80 years back / 20 forward
        let now = chrono::Local::now().year() as i64;
        let start = now - 80;
        year += start - start.rem_euclid(100);
        if year < start {
            year += 100;
        }
    }
    if hour12 || pm.is_some() {
        if pm == Some(true) {
            hour += 12;
        }
    }
    if !lenient {
        let d = NaiveDate::from_ymd_opt(i32::try_from(year).ok()?, u32::try_from(month).ok()?, u32::try_from(day).ok()?)?;
        return d.and_hms_opt(u32::try_from(hour).ok()?, u32::try_from(minute).ok()?, u32::try_from(second).ok()?);
    }
    let months = year * 12 + month - 1;
    let first = NaiveDate::from_ymd_opt(i32::try_from(months.div_euclid(12)).ok()?, (months.rem_euclid(12) + 1) as u32, 1)?;
    let d = first.checked_add_signed(Duration::days(day - 1))?.and_hms_opt(0, 0, 0)?;
    d.checked_add_signed(Duration::seconds(hour * 3600 + minute * 60 + second))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(pat: &str, lenient: bool, s: &str) -> String {
        let mut f = IntlDateFormatter::create("en_US", NONE, MEDIUM);
        f.set_pattern(pat);
        f.set_lenient(lenient);
        f.parse(s).map(|d| d.format("%Y-%m-%d %H:%M:%S").to_string()).unwrap_or("false".into())
    }

    #[test]
    fn parse_like_icu() {
        assert_eq!(p("HH:mm:ss", true, "24:00:00"), "1970-01-02 00:00:00");
        assert_eq!(p("HH:mm:ss", false, "24:00:00"), "false");
        assert_eq!(p("HH:mm:ss", true, "25:00:00"), "false");
        assert_eq!(p("HH:mm:ss", true, "23:99:00"), "1970-01-02 00:39:00");
        assert_eq!(p("HH:mm:ss", false, "12:30:00 junk"), "1970-01-01 12:30:00");
        assert_eq!(p("HH:mm:ss", false, " 12:30:00"), "1970-01-01 12:30:00");
        assert_eq!(p("HH:mm:ss", true, "12 :30:00"), "1970-01-01 12:30:00");
        assert_eq!(p("HH:mm:ss", false, "12 :30:00"), "false");
        assert_eq!(p("HH:mm:ss", true, "12.30.00"), "1970-01-01 12:30:00");
        assert_eq!(p("HH:mm:ss", false, "12.30.00"), "false");
        assert_eq!(p("HH:mm:ss", true, "123:00:00"), "false");
        assert_eq!(p("h:mm:ss a", true, "3:15:00PM"), "1970-01-01 15:15:00");
        assert_eq!(p("h:mm:ss a", false, "3:15:00PM"), "false");
        assert_eq!(p("h:mm:ss a", false, "3:15:00 P"), "1970-01-01 15:15:00");
        assert_eq!(p("h:mm:ss a", false, "12:00:00 AM"), "1970-01-01 00:00:00");
        assert_eq!(p("h:mm:ss a", false, "0:00:00 PM"), "1970-01-01 12:00:00");
        assert_eq!(p("h:mm:ss a", true, "13:00:00 PM"), "1970-01-02 01:00:00");
        assert_eq!(p("h:mm:ss a", false, "13:00:00 PM"), "false");
        assert_eq!(p("h:mm:ss a", true, "3:15:00 XM"), "false");
        assert_eq!(p("y-MM-dd'T'HH:mm:ss", true, "2024-01-02 10:11:12"), "2024-01-02 10:11:12");
        assert_eq!(p("y-MM-dd HH:mm:ss", false, "2024-01-02T10:11:12"), "false");
        assert_eq!(p("y-MM-dd'T'HH:mm:ss", true, "2024-01-02T10:11"), "false");
        assert_eq!(p("y-MM-dd'T'HH:mm:ss", true, "2024-13-02T10:11:12"), "2025-01-02 10:11:12");
        assert_eq!(p("y-MM-dd'T'HH:mm:ss", true, "2024-1-2T1:2:3"), "2024-01-02 01:02:03");
        assert_eq!(p("MMM d, y, h:mm:ss a", true, "Jan 2, 2024 3:15:00 PM"), "2024-01-02 15:15:00");
        assert_eq!(p("MMM d, y, h:mm:ss a", true, "January 2, 2024, 3:15:00 PM"), "2024-01-02 15:15:00");
        assert_eq!(p("MMM d, y, h:mm:ss a", true, "jan 2, 2024, 3:15:00 pm"), "2024-01-02 15:15:00");
        assert_eq!(p("MMM d, y, h:mm:ss a", true, "Jan 2, 2024, 3:15 PM"), "false");
    }

    #[test]
    fn style_patterns() {
        assert_eq!(style_pattern(locale_data("en_US"), MEDIUM, MEDIUM), "MMM d, y, h:mm:ss a");
        assert_eq!(style_pattern(locale_data("en_US"), NONE, MEDIUM), "h:mm:ss a");
        assert_eq!(style_pattern(locale_data("de_DE"), MEDIUM, SHORT), "dd.MM.y, HH:mm");
    }
}
