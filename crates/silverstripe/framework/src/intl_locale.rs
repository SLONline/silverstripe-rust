//! PHP intl `Locale` (ICU 57.2 uloc) – the display names: getDisplayName(), getDisplayLanguage(),
//! getDisplayRegion(), getDisplayScript() and getDisplayVariant().
//!
//! A port of the ICU code PHP calls (uloc.cpp: the locale ID parts and keywords, uloc_tag.c:
//! uloc_forLanguageTag() for IDs with BCP 47 extensions, uloc_keytype.cpp, locdispnames.cpp:
//! uloc_getDisplayName(), locresdata.cpp: the deprecated codes) and of PHP's
//! get_icu_disp_value_src_php(), with the ICU names of the generated locale data
//! (`view::locale_data`). `None` is PHP's `false`.

use std::borrow::Cow;

use crate::view::i18n::{locale_data, LocaleData};
use crate::view::locale_data::LOCALES;
use crate::view::locale_data::{
    BCP_TYPE_ALIAS, CURRENCY_CODES, KEY_CODES, KEY_MAP, LANGUAGE_CODES, REGION_CODES, SCRIPT_CODES, TYPE_ALIAS,
    TYPE_CODES, TYPE_MAP, VARIANT_CODES,
};

/// uloc_getDefault() of the PHP CLI/FPM (intl.default_locale not set)
const DEFAULT_LOCALE: &str = "en_US_POSIX";
/// ULOC_FULLNAME_CAPACITY
const FULLNAME_CAPACITY: usize = 157;
/// ULOC_KEYWORD_BUFFER_LEN
const KEYWORD_BUFFER_LEN: usize = 25;
/// ULOC_MAX_NO_KEYWORDS
const MAX_NO_KEYWORDS: usize = 25;

/// a failed ICU call (PHP returns false)
#[derive(Debug, PartialEq)]
struct IcuError;

type IcuResult<T> = Result<T, IcuError>;

/// PHP intl `Locale`
pub struct Locale;

impl Locale {
    /// Locale::getDisplayName($locale, $inLocale)
    pub fn get_display_name(locale: &str, in_locale: &str) -> Option<String> {
        let locale = php_locale(locale)?;
        display_name(&locale, display_data(in_locale)).ok()
    }

    /// Locale::getDisplayLanguage($locale, $inLocale): a grandfathered tag is named by its preferred tag
    pub fn get_display_language(locale: &str, in_locale: &str) -> Option<String> {
        let mut locale = php_locale(locale)?;
        if let Some(i) = PHP_GRANDFATHERED.iter().position(|g| g.eq_ignore_ascii_case(&locale)) {
            locale = PHP_PREFERRED_GRANDFATHERED[i].unwrap_or(PHP_GRANDFATHERED[i]).to_string();
        }
        Some(display_language(&locale, display_data(in_locale)))
    }

    /// Locale::getDisplayRegion($locale, $inLocale)
    pub fn get_display_region(locale: &str, in_locale: &str) -> Option<String> {
        let locale = php_locale_not_grandfathered(locale)?;
        Some(display_country(&locale, display_data(in_locale)))
    }

    /// Locale::getDisplayScript($locale, $inLocale)
    pub fn get_display_script(locale: &str, in_locale: &str) -> Option<String> {
        let locale = php_locale_not_grandfathered(locale)?;
        let data = display_data(in_locale);
        let script = uloc_get_script(locale.as_bytes());
        if script.is_empty() {
            return Some(String::new());
        }
        // uloc_getDisplayScript(): "Scripts%stand-alone", or "Scripts" when the display locale fell
        // back to the default locale
        let names = if data.default_warning { data.scripts_in_context() } else { data.scripts() };
        Some(named(SCRIPT_CODES, names, &script).map(String::from).unwrap_or(script))
    }

    /// Locale::getDisplayVariant($locale, $inLocale)
    pub fn get_display_variant(locale: &str, in_locale: &str) -> Option<String> {
        let locale = php_locale_not_grandfathered(locale)?;
        display_variant(&locale, display_data(in_locale)).ok()
    }
}

/// get_icu_disp_value_src_php(): an over-long locale fails, an empty one is the default locale
fn php_locale(locale: &str) -> Option<String> {
    if locale.len() > FULLNAME_CAPACITY {
        return None;
    }
    Some(if locale.is_empty() { DEFAULT_LOCALE.to_string() } else { locale.to_string() })
}

/// … and a grandfathered tag has no script, region or variant
fn php_locale_not_grandfathered(locale: &str) -> Option<String> {
    let locale = php_locale(locale)?;
    if PHP_GRANDFATHERED.iter().any(|g| g.eq_ignore_ascii_case(&locale)) {
        return None;
    }
    Some(locale)
}

// ### the display locale ##################################################################

/// the display names of a display locale: its generated locale data (None: ICU's root, the codes)
#[derive(Clone, Copy)]
struct Disp {
    data: Option<&'static LocaleData>,
    /// U_USING_DEFAULT_WARNING: ICU has no such locale and took the default one
    default_warning: bool,
}

macro_rules! disp_tables {
    ($($name:ident),*) => {
        impl Disp {
            $(fn $name(self) -> &'static [&'static str] {
                self.data.map(|d| d.$name).unwrap_or(&[])
            })*
        }
    };
}
disp_tables!(languages, regions, scripts, scripts_in_context, variants, keys, types, currency_names);

impl Disp {
    /// localeDisplayPattern (root's without data)
    fn display_pattern(self) -> (&'static str, &'static str) {
        self.data.map(|d| d.display_pattern).unwrap_or(("{0} ({1})", "{0}, {1}"))
    }
}

/// ures_open(U_ICUDATA_LANG, $inLocale): the bundle of the base name (BCP 47 converted) or its
/// parents; root for an empty one; the default locale (en_US_POSIX → en) for an unknown language.
/// Only the generated locales have names: another ICU locale takes those of its language (else
/// en_US), the traditional Chinese ones those of zh_TW (an alias of zh_Hant_TW).
fn display_data(in_locale: &str) -> Disp {
    let converted = convert_bcp47(in_locale).unwrap_or(Cow::Borrowed(in_locale));
    let id = converted.as_bytes();
    let (language, end) = uloc_get_language(id);
    if language.is_empty() || language == "root" {
        return Disp { data: None, default_warning: false };
    }
    // a POSIX charset ("nl.utf8") stays in the bundle name: without a parent it is unknown
    let known = ICU_LANG_LANGUAGES.contains(&language.as_str()) && at(id, end) != b'.';
    if !known {
        return Disp { data: Some(locale_data(DEFAULT_LOCALE)), default_warning: true };
    }
    let language = match language.as_str() {
        "in" => "id".to_string(),
        "iw" => "he_IL".to_string(),
        "no" => "nb".to_string(),
        "mo" => "ro".to_string(),
        _ => language,
    };
    let script = uloc_get_script(id);
    let country = uloc_get_country(id);
    if language == "zh" && (script == "Hant" || (script.is_empty() && ["TW", "HK", "MO"].contains(&country.as_str()))) {
        return Disp { data: Some(locale_data("zh_TW")), default_warning: false };
    }
    let mut base = language.clone();
    if !script.is_empty() {
        base = format!("{base}_{script}");
    }
    if !country.is_empty() {
        let with_country = format!("{base}_{country}");
        if LOCALES.iter().any(|d| d.locale == with_country) {
            base = with_country;
        }
    }
    Disp { data: Some(locale_data(&base)), default_warning: false }
}

// ### the generated display names ##########################################################

/// the name of a code in a table of the display locale ('' = not named)
fn named(codes: &[&str], names: &'static [&'static str], code: &str) -> Option<&'static str> {
    codes.iter().position(|c| *c == code).and_then(|i| names.get(i).copied()).filter(|n| !n.is_empty())
}

/// uloc_getTableStringWithFallback() of "Languages" / "Countries": a deprecated code is looked up
/// as its replacement
fn named_or_replacement(
    codes: &[&str],
    names: &'static [&'static str],
    code: &str,
    deprecated: &[(&str, &str)],
) -> Option<&'static str> {
    if codes.contains(&code) {
        return named(codes, names, code);
    }
    let replacement = deprecated.iter().find(|(d, _)| *d == code).map(|(_, r)| *r)?;
    named(codes, names, replacement)
}

/// uloc_getDisplayLanguage(): the code itself without a name ('' without a language)
fn display_language(locale: &str, data: Disp) -> String {
    let language = uloc_get_language(locale.as_bytes()).0;
    if language.is_empty() {
        return language;
    }
    // a language code should not be a number
    if strtol(&language) != 0 {
        return language;
    }
    named_or_replacement(LANGUAGE_CODES, data.languages(), &language, DEPRECATED_LANGUAGES).map(String::from).unwrap_or(language)
}

/// uloc_getDisplayCountry()
fn display_country(locale: &str, data: Disp) -> String {
    let country = uloc_get_country(locale.as_bytes());
    if country.is_empty() {
        return country;
    }
    named_or_replacement(REGION_CODES, data.regions(), &country, DEPRECATED_COUNTRIES).map(String::from).unwrap_or(country)
}

/// uloc_getDisplayScriptInContext() (the "Scripts" names, as getDisplayName() uses)
fn display_script_in_context(locale: &str, data: Disp) -> String {
    let script = uloc_get_script(locale.as_bytes());
    if script.is_empty() {
        return script;
    }
    named(SCRIPT_CODES, data.scripts_in_context(), &script).map(String::from).unwrap_or(script)
}

/// uloc_getDisplayVariant()
fn display_variant(locale: &str, data: Disp) -> IcuResult<String> {
    let variant = uloc_get_variant(locale)?;
    if variant.is_empty() {
        return Ok(variant);
    }
    Ok(named(VARIANT_CODES, data.variants(), &variant).map(String::from).unwrap_or(variant))
}

/// uloc_getDisplayKeyword()
fn display_keyword(keyword: &str, data: Disp) -> String {
    named(KEY_CODES, data.keys(), keyword).map(String::from).unwrap_or_else(|| keyword.to_string())
}

/// uloc_getDisplayKeywordValue(): a currency by its "Currencies" name, else the "Types" name
fn display_keyword_value(locale: &str, keyword: &str, data: Disp) -> IcuResult<String> {
    let value = uloc_get_keyword_value(locale, keyword)?;
    let name = if keyword.eq_ignore_ascii_case("currency") {
        named(CURRENCY_CODES, data.currency_names(), &value)
    } else {
        TYPE_CODES.iter().position(|(k, t)| *k == keyword && *t == value).and_then(|i| data.types().get(i).copied()).filter(|n| !n.is_empty())
    };
    Ok(name.map(String::from).unwrap_or(value))
}

/// uloc_getDisplayName(): the language, then the script, country, variant and keywords in the
/// locale's display pattern (the pattern's parentheses in them become brackets)
fn display_name(locale: &str, data: Disp) -> IcuResult<String> {
    let (pattern, separator) = data.display_pattern();
    let (p0, p1) = (separator.find("{0}"), separator.find("{1}"));
    let separator = match (p0, p1) {
        (Some(p0), Some(p1)) if p0 <= p1 => &separator[p0 + 3..p1],
        _ => return Err(IcuError),
    };
    let (mut open, mut close) = (('(', '['), (')', ']'));
    let (sub0, sub1) = if pattern == "{0} ({1})" {
        (0, 5)
    } else {
        let (Some(p0), Some(p1)) = (pattern.find("{0}"), pattern.find("{1}")) else { return Err(IcuError) };
        if pattern.contains('（') {
            (open, close) = (('（', '［'), ('）', '］'));
        }
        (p0, p1)
    };
    let language = display_language(locale, data);
    let mut parts = vec![display_script_in_context(locale, data), display_country(locale, data), display_variant(locale, data)?];
    for keyword in uloc_open_keywords(locale)? {
        let key = display_keyword(&keyword, data);
        let value = display_keyword_value(locale, &keyword, data)?;
        parts.push(if value.is_empty() { key } else { format!("{key}={value}") });
    }
    let rest = parts
        .into_iter()
        .filter(|p| !p.is_empty())
        .map(|p| p.replace(open.0, &open.1.to_string()).replace(close.0, &close.1.to_string()))
        .collect::<Vec<_>>()
        .join(separator);
    Ok(match (language.is_empty(), rest.is_empty()) {
        (false, false) => {
            // the (very odd) pattern with {1} before {0} swaps the parts
            let (first, second, a, b) = if sub0 <= sub1 { (&language, &rest, sub0, sub1) } else { (&rest, &language, sub1, sub0) };
            format!("{}{first}{}{second}{}", &pattern[..a], &pattern[a + 3..b], &pattern[b + 3..])
        }
        (false, true) => language,
        (true, false) => rest,
        (true, true) => String::new(),
    })
}

// ### uloc.cpp: the parts of a locale ID ###################################################

/// the byte at `i` of a C string (0 past its end)
fn at(s: &[u8], i: usize) -> u8 {
    s.get(i).copied().unwrap_or(0)
}

/// _isIDSeparator()
fn is_sep(c: u8) -> bool {
    c == b'_' || c == b'-'
}

/// _isTerminator(): the POSIX codepage after '.' and the keywords after '@' end the ID
fn is_term(c: u8) -> bool {
    c == 0 || c == b'.' || c == b'@'
}

/// strtol() of a code: its leading number
fn strtol(s: &str) -> i64 {
    let t = s.trim_start();
    let (sign, digits) = match t.as_bytes().first() {
        Some(b'-') => (-1, &t[1..]),
        Some(b'+') => (1, &t[1..]),
        _ => (1, t),
    };
    let n: String = digits.chars().take_while(|c| c.is_ascii_digit()).collect();
    n.parse::<i64>().map(|v| v * sign).unwrap_or(0)
}

/// ulocimp_getLanguage(): the language (with an `x-` / `i-` prefix, lower case, a 3 letter code as
/// its 2 letter one) and where it ends
fn uloc_get_language(id: &[u8]) -> (String, usize) {
    let mut language = String::new();
    let mut i = 0;
    let prefixed = matches!(at(id, 0), b'x' | b'X' | b'i' | b'I') && is_sep(at(id, 1));
    if prefixed {
        language.push(at(id, 0).to_ascii_lowercase() as char);
        language.push('-');
        i = 2;
    }
    while !is_term(at(id, i)) && !is_sep(at(id, i)) {
        language.push(at(id, i).to_ascii_lowercase() as char);
        i += 1;
    }
    if !prefixed && language.len() == 3 {
        if let Some((_, two)) = LANGUAGES_3.iter().find(|(three, _)| *three == language) {
            language = two.to_string();
        }
    }
    (language, i)
}

/// ulocimp_getScript() at `start`: exactly 4 letters (title case) and where it ends
fn get_script_at(id: &[u8], start: usize) -> (String, usize) {
    let mut len = 0;
    while !is_term(at(id, start + len)) && !is_sep(at(id, start + len)) && at(id, start + len).is_ascii_alphabetic() {
        len += 1;
    }
    if len != 4 {
        return (String::new(), start);
    }
    let s = &id[start..start + 4];
    let script = std::iter::once(s[0].to_ascii_uppercase() as char).chain(s[1..].iter().map(|c| c.to_ascii_lowercase() as char)).collect();
    (script, start + 4)
}

/// ulocimp_getCountry() at `start`: 2 or 3 characters (upper case, a 3 letter code as its 2 letter
/// one) and where it ends
fn get_country_at(id: &[u8], start: usize) -> (String, usize) {
    let mut len = 0;
    while !is_term(at(id, start + len)) && !is_sep(at(id, start + len)) {
        len += 1;
    }
    if len != 2 && len != 3 {
        return (String::new(), start);
    }
    let country: String = id[start..start + len].iter().map(|c| c.to_ascii_uppercase() as char).collect();
    if len == 3 {
        if let Some((_, two)) = COUNTRIES_3.iter().find(|(three, _)| *three == country) {
            // (ICU 57 advances by the length of the 2 letter code)
            return (two.to_string(), start + 2);
        }
    }
    (country, start + len)
}

/// uloc_getScript()
fn uloc_get_script(id: &[u8]) -> String {
    let (_, end) = uloc_get_language(id);
    if !is_sep(at(id, end)) {
        return String::new();
    }
    get_script_at(id, end + 1).0
}

/// uloc_getCountry()
fn uloc_get_country(id: &[u8]) -> String {
    let (_, mut pos) = uloc_get_language(id);
    if !is_sep(at(id, pos)) {
        return String::new();
    }
    let (_, script_end) = get_script_at(id, pos + 1);
    if script_end != pos + 1 {
        pos = script_end;
    }
    if !is_sep(at(id, pos)) {
        return String::new();
    }
    get_country_at(id, pos + 1).0
}

/// _getVariantEx(): the variant after a separator (upper case, '-' as '_'); without one, what
/// follows an '@' (the POSIX form)
fn get_variant_ex(id: &[u8], start: usize, prev: u8) -> String {
    let mut variant = String::new();
    let mut pos = start;
    if is_sep(prev) {
        while !is_term(at(id, pos)) {
            let c = at(id, pos).to_ascii_uppercase();
            variant.push(if c == b'-' { '_' } else { c as char });
            pos += 1;
        }
    }
    if variant.is_empty() {
        if prev == b'@' {
            pos = start;
        } else if let Some(k) = id[start.min(id.len())..].iter().position(|c| *c == b'@') {
            pos = start + k + 1;
        } else {
            return variant;
        }
        while !is_term(at(id, pos)) {
            let c = at(id, pos).to_ascii_uppercase();
            variant.push(if c == b'-' || c == b',' { '_' } else { c as char });
            pos += 1;
        }
    }
    variant
}

/// uloc_getVariant() (of the ID converted from a BCP 47 tag with extensions)
fn uloc_get_variant(locale: &str) -> IcuResult<String> {
    let converted = convert_bcp47(locale)?;
    let id = converted.as_bytes();
    let (_, mut pos) = uloc_get_language(id);
    if !is_sep(at(id, pos)) {
        return Ok(String::new());
    }
    let (_, script_end) = get_script_at(id, pos + 1);
    if script_end != pos + 1 {
        pos = script_end;
    }
    if !is_sep(at(id, pos)) {
        return Ok(String::new());
    }
    let (_, country_end) = get_country_at(id, pos + 1);
    if country_end != pos + 1 {
        pos = country_end;
    }
    if !is_sep(at(id, pos)) {
        return Ok(String::new());
    }
    // without a country, skip a possible extra separator
    if pos != country_end && is_sep(at(id, pos + 1)) {
        pos += 1;
    }
    Ok(get_variant_ex(id, pos + 1, at(id, pos)))
}

/// _getKeywords(): the keyword names after '@' (lower case, without spaces, the first of a duplicate),
/// sorted
fn get_keywords(s: &[u8]) -> IcuResult<Vec<String>> {
    let mut keywords: Vec<String> = vec![];
    let mut pos = Some(0);
    while let Some(mut p) = pos {
        while at(s, p) == b' ' {
            p += 1;
        }
        if at(s, p) == 0 {
            break;
        }
        if keywords.len() == MAX_NO_KEYWORDS {
            return Err(IcuError);
        }
        let find = |c: u8| s[p.min(s.len())..].iter().position(|x| *x == c).map(|k| p + k);
        let (equal, semicolon) = (find(b'='), find(b';'));
        let Some(equal) = equal else { return Err(IcuError) };
        if semicolon.is_some_and(|sc| sc < equal) || equal - p >= KEYWORD_BUFFER_LEN {
            return Err(IcuError);
        }
        let keyword: String = s[p..equal].iter().filter(|c| **c != b' ').map(|c| c.to_ascii_lowercase() as char).collect();
        if keyword.is_empty() {
            return Err(IcuError);
        }
        let mut v = equal + 1;
        while at(s, v) == b' ' {
            v += 1;
        }
        if at(s, v) == 0 || Some(v) == semicolon {
            return Err(IcuError);
        }
        pos = semicolon.map(|sc| sc + 1);
        if !keywords.contains(&keyword) {
            keywords.push(keyword);
        }
    }
    keywords.sort();
    Ok(keywords)
}

/// uloc_openKeywords()
fn uloc_open_keywords(locale: &str) -> IcuResult<Vec<String>> {
    let converted = convert_bcp47(locale)?;
    let id = converted.as_bytes();
    match id.iter().position(|c| *c == b'@') {
        Some(k) => get_keywords(&id[k + 1..]),
        None => Ok(vec![]),
    }
}

/// uloc_getKeywordValue() ('' without the keyword)
fn uloc_get_keyword_value(locale: &str, keyword: &str) -> IcuResult<String> {
    let converted = convert_bcp47(locale)?;
    let id = converted.as_bytes();
    let Some(mut start) = id.iter().position(|c| *c == b'@') else { return Ok(String::new()) };
    if keyword.len() >= KEYWORD_BUFFER_LEN {
        return Err(IcuError);
    }
    let name = keyword.to_ascii_lowercase();
    loop {
        start += 1;
        while at(id, start) == b' ' {
            start += 1;
        }
        let Some(equal) = id[start.min(id.len())..].iter().position(|c| *c == b'=').map(|k| start + k) else { break };
        if equal - start >= KEYWORD_BUFFER_LEN {
            return Err(IcuError);
        }
        let mut end = equal;
        while end > start && id[end - 1] == b' ' {
            end -= 1;
        }
        let local: String = id[start..end].iter().map(|c| c.to_ascii_lowercase() as char).collect();
        let next = id[equal..].iter().position(|c| *c == b';').map(|k| equal + k);
        if local == name {
            let mut v = equal + 1;
            while at(id, v) == b' ' {
                v += 1;
            }
            let mut e = next.unwrap_or(id.len());
            while e > v && id[e - 1] == b' ' {
                e -= 1;
            }
            return Ok(String::from_utf8_lossy(&id[v..e.max(v)]).into_owned());
        }
        match next {
            Some(n) => start = n,
            None => break,
        }
    }
    Ok(String::new())
}

// ### BCP 47 (uloc_tag.c, uloc_keytype.cpp) ################################################

/// getShortestSubtagLength(): the shortest subtag that a separator follows
fn shortest_subtag_length(id: &str) -> usize {
    let mut length = id.len();
    let mut run = 0;
    let mut reset = true;
    for c in id.bytes() {
        if c != b'_' && c != b'-' {
            if reset {
                run = 0;
                reset = false;
            }
            run += 1;
        } else {
            if run != 0 && run < length {
                length = run;
            }
            reset = true;
        }
    }
    length
}

/// _ConvertBCP47() where _hasBCP47Extension(): an ID without '@' and with a one letter subtag is read
/// as a BCP 47 tag (uloc_forLanguageTag()); an empty result keeps the ID
fn convert_bcp47(id: &str) -> IcuResult<Cow<'_, str>> {
    if id.contains('@') || shortest_subtag_length(id) != 1 {
        return Ok(Cow::Borrowed(id));
    }
    let converted = for_language_tag(id)?;
    if converted.is_empty() {
        return Ok(Cow::Borrowed(id));
    }
    if converted.len() >= FULLNAME_CAPACITY {
        return Err(IcuError);
    }
    Ok(Cow::Owned(converted))
}

/// ULanguageTag
#[derive(Default)]
struct LanguageTag {
    language: String,
    extlang: Vec<String>,
    script: String,
    region: String,
    variants: Vec<String>,
    /// sorted by key
    extensions: Vec<(String, String)>,
    privateuse: String,
}

fn alpha(s: &str) -> bool {
    s.bytes().all(|c| c.is_ascii_alphabetic())
}

fn alnum(s: &str) -> bool {
    s.bytes().all(|c| c.is_ascii_alphanumeric())
}

fn is_language_subtag(s: &str) -> bool {
    (2..=8).contains(&s.len()) && alpha(s)
}

fn is_extlang_subtag(s: &str) -> bool {
    s.len() == 3 && alpha(s)
}

fn is_script_subtag(s: &str) -> bool {
    s.len() == 4 && alpha(s)
}

fn is_region_subtag(s: &str) -> bool {
    (s.len() == 2 && alpha(s)) || (s.len() == 3 && s.bytes().all(|c| c.is_ascii_digit()))
}

fn is_variant_subtag(s: &str) -> bool {
    ((5..=8).contains(&s.len()) && alnum(s)) || (s.len() == 4 && s.as_bytes()[0].is_ascii_digit() && alnum(&s[1..]))
}

fn is_privateuse_variant_subtag(s: &str) -> bool {
    (1..=8).contains(&s.len()) && alnum(s)
}

fn is_extension_singleton(s: &str) -> bool {
    s.len() == 1 && alpha(s) && !s.eq_ignore_ascii_case("x")
}

fn is_extension_subtag(s: &str) -> bool {
    (2..=8).contains(&s.len()) && alnum(s)
}

fn is_privateuse_value_subtag(s: &str) -> bool {
    (1..=8).contains(&s.len()) && alnum(s)
}

/// ultag_isUnicodeLocaleKey()
fn is_unicode_locale_key(s: &str) -> bool {
    s.len() == 2 && alnum(s)
}

/// _addExtensionToList(…, FALSE): sorted by key, false for a duplicate key
fn add_extension(list: &mut Vec<(String, String)>, key: &str, value: &str) -> bool {
    match list.binary_search_by(|(k, _)| k.as_bytes().cmp(key.as_bytes())) {
        Ok(_) => false,
        Err(i) => {
            list.insert(i, (key.to_string(), value.to_string()));
            true
        }
    }
}

const LANG: u8 = 0x01;
const EXTL: u8 = 0x02;
const SCRT: u8 = 0x04;
const REGN: u8 = 0x08;
const VART: u8 = 0x10;
const EXTS: u8 = 0x20;
const EXTV: u8 = 0x40;
const PRIV: u8 = 0x80;

/// ultag_parse(): as far as the tag is well-formed
fn ultag_parse(tag: &str) -> LanguageTag {
    let mut t = LanguageTag::default();
    if tag.len() < 2 {
        return t;
    }
    let buf = ULTAG_GRANDFATHERED
        .iter()
        .find(|(g, _)| g.eq_ignore_ascii_case(tag))
        .map(|(_, p)| p.to_string())
        .unwrap_or_else(|| tag.to_string());
    let tokens: Vec<&str> = buf.split('-').collect();
    let mut next = LANG | PRIV;
    let mut privateuse_var = false;
    // the extension being read: its key and value subtags
    let mut ext: Option<(String, Vec<&str>)> = None;
    let mut i = 0;
    'parse: while i < tokens.len() {
        let sub = tokens[i];
        i += 1;
        if next & LANG != 0 && is_language_subtag(sub) {
            t.language = sub.to_ascii_lowercase();
            next = EXTL | SCRT | REGN | VART | EXTS | PRIV;
            continue;
        }
        if next & EXTL != 0 && is_extlang_subtag(sub) {
            t.extlang.push(sub.to_ascii_lowercase());
            next = if t.extlang.len() < 3 { EXTL | SCRT | REGN | VART | EXTS | PRIV } else { SCRT | REGN | VART | EXTS | PRIV };
            continue;
        }
        if next & SCRT != 0 && is_script_subtag(sub) {
            t.script = sub[..1].to_ascii_uppercase() + &sub[1..].to_ascii_lowercase();
            next = REGN | VART | EXTS | PRIV;
            continue;
        }
        if next & REGN != 0 && is_region_subtag(sub) {
            t.region = sub.to_ascii_uppercase();
            next = VART | EXTS | PRIV;
            continue;
        }
        if next & VART != 0 && (is_variant_subtag(sub) || (privateuse_var && is_privateuse_variant_subtag(sub))) {
            let variant = sub.to_ascii_uppercase();
            if t.variants.contains(&variant) {
                break;
            }
            t.variants.push(variant);
            next = VART | EXTS | PRIV;
            continue;
        }
        if next & EXTS != 0 && is_extension_singleton(sub) {
            if let Some((key, values)) = ext.take() {
                if values.is_empty() || !add_extension(&mut t.extensions, &key, &values.join("-").to_ascii_lowercase()) {
                    break;
                }
            }
            ext = Some((sub.to_ascii_lowercase(), vec![]));
            next = EXTV;
            continue;
        }
        if next & EXTV != 0 && is_extension_subtag(sub) {
            if let Some((_, values)) = ext.as_mut() {
                values.push(sub);
            }
            next = EXTS | EXTV | PRIV;
            continue;
        }
        if next & PRIV != 0 && sub.as_bytes().first().map(|c| c.to_ascii_lowercase()) == Some(b'x') {
            if let Some((key, values)) = ext.take() {
                if values.is_empty() || !add_extension(&mut t.extensions, &key, &values.join("-").to_ascii_lowercase()) {
                    break;
                }
            }
            if i >= tokens.len() {
                // empty private use subtag
                break;
            }
            let start = i;
            let mut good = start;
            while i < tokens.len() {
                let s = tokens[i];
                i += 1;
                if s.starts_with("lvariant") {
                    next = VART;
                    privateuse_var = true;
                    continue 'parse;
                } else if is_privateuse_value_subtag(s) {
                    good = i;
                } else {
                    break;
                }
            }
            if good > start {
                t.privateuse = tokens[start..good].join("-").to_ascii_lowercase();
            }
        }
        // an illegal subtag (or the private use) ends the tag
        break;
    }
    if let Some((key, values)) = ext {
        if !values.is_empty() {
            add_extension(&mut t.extensions, &key, &values.join("-").to_ascii_lowercase());
        }
    }
    t
}

/// uloc_forLanguageTag(): the ICU locale ID of a BCP 47 tag (the well-formed part)
fn for_language_tag(tag: &str) -> IcuResult<String> {
    let t = ultag_parse(tag);
    let mut id = String::new();
    let language = t.extlang.first().unwrap_or(&t.language);
    if language != "und" {
        id.push_str(language);
    }
    if !t.script.is_empty() {
        id.push('_');
        id.push_str(&t.script);
    }
    if !t.region.is_empty() {
        id.push('_');
        id.push_str(&t.region);
    }
    if !t.variants.is_empty() {
        if t.region.is_empty() {
            id.push('_');
        }
        for v in &t.variants {
            id.push('_');
            id.push_str(v);
        }
    }
    if !t.extensions.is_empty() || !t.privateuse.is_empty() {
        if id.is_empty() && !t.extensions.is_empty() {
            id.push_str("und");
        }
        id.push_str(&append_keywords(&t)?);
    }
    Ok(id)
}

/// _appendKeywords(): the extensions and the private use as keywords (with ICU's "_POSIX" after any
/// variant)
fn append_keywords(t: &LanguageTag) -> IcuResult<String> {
    let mut keywords: Vec<(String, String)> = vec![];
    let mut posix_variant = !t.variants.is_empty();
    for (key, value) in &t.extensions {
        if key == "u" {
            append_ldml_extension_as_keywords(value, &mut keywords, &mut posix_variant)?;
        } else if !add_extension(&mut keywords, key, value) {
            return Err(IcuError);
        }
    }
    if !t.privateuse.is_empty() && !add_extension(&mut keywords, "x", &t.privateuse) {
        return Err(IcuError);
    }
    let mut out = String::new();
    if posix_variant {
        out.push_str("_POSIX");
    }
    for (i, (k, v)) in keywords.iter().enumerate() {
        out.push(if i == 0 { '@' } else { ';' });
        out.push_str(k);
        out.push('=');
        out.push_str(v);
    }
    Ok(out)
}

/// _appendLDMLExtensionAsKeywords(): the attributes and the key-type pairs of a `u` extension as
/// legacy keywords (`u-va-posix` is the POSIX variant)
fn append_ldml_extension_as_keywords(ldmlext: &str, append_to: &mut Vec<(String, String)>, posix_variant: &mut bool) -> IcuResult<()> {
    let variant_exists = *posix_variant;
    *posix_variant = false;
    let tokens: Vec<&str> = ldmlext.split('-').collect();
    let mut keywords: Vec<(String, String)> = vec![];
    let first_key = tokens.iter().position(|s| is_unicode_locale_key(s)).unwrap_or(tokens.len());
    let mut attributes: Vec<&str> = vec![];
    for attribute in &tokens[..first_key] {
        match attributes.binary_search_by(|a| a.as_bytes().cmp(attribute.as_bytes())) {
            Ok(_) => return Err(IcuError),
            Err(i) => attributes.insert(i, attribute),
        }
    }
    if !attributes.is_empty() {
        add_extension(&mut keywords, "attribute", &attributes.join("-"));
    }
    let mut i = first_key;
    while i < tokens.len() {
        let bcp_key = tokens[i];
        i += 1;
        let mut types = vec![];
        while i < tokens.len() && !is_unicode_locale_key(tokens[i]) {
            types.push(tokens[i]);
            i += 1;
        }
        let key = to_legacy_key(bcp_key).ok_or(IcuError)?;
        let value = if types.is_empty() {
            "yes".to_string()
        } else {
            let bcp_type = types.join("-");
            if bcp_type.len() >= 128 {
                return Err(IcuError);
            }
            to_legacy_type(&key, &bcp_type).ok_or(IcuError)?
        };
        if !variant_exists && key == "va" && value == "posix" {
            *posix_variant = true;
        } else if !add_extension(&mut keywords, &key, &value) {
            return Err(IcuError);
        }
    }
    for (k, v) in keywords {
        add_extension(append_to, &k, &v);
    }
    Ok(())
}

/// the legacy and BCP 47 keys of keyTypeData's keyMap that match a key (case-insensitively; the
/// last one wins, as in ICU's hash table)
fn key_data(key: &str) -> Option<(&'static str, &'static str)> {
    KEY_MAP
        .iter()
        .map(|(legacy, bcp)| (*legacy, if bcp.is_empty() { *legacy } else { *bcp }))
        .filter(|(legacy, bcp)| legacy.eq_ignore_ascii_case(key) || bcp.eq_ignore_ascii_case(key))
        .last()
}

/// uloc_toLegacyKey(): the legacy key, else the key itself (lower case) if well-formed
fn to_legacy_key(key: &str) -> Option<String> {
    match key_data(key) {
        Some((legacy, _)) => Some(legacy.to_string()),
        None => alnum(key).then(|| key.to_ascii_lowercase()),
    }
}

/// uloc_toLegacyType(): the legacy type (by type, BCP 47 type or an alias of either; the last one
/// wins, as in ICU's hash table), a special type as it is, else the type itself (lower case) if
/// well-formed
fn to_legacy_type(key: &str, bcp_type: &str) -> Option<String> {
    if let Some((legacy_key, bcp_key)) = key_data(key) {
        let mut found: Option<&str> = None;
        let (mut codepoints, mut reorder_code, mut rg_key_value) = (false, false, false);
        for (_, legacy, bcp) in TYPE_MAP.iter().filter(|(k, _, _)| *k == legacy_key) {
            match *legacy {
                "CODEPOINTS" => codepoints = true,
                "REORDER_CODE" => reorder_code = true,
                "RG_KEY_VALUE" => rg_key_value = true,
                _ => {
                    let bcp = if bcp.is_empty() { *legacy } else { *bcp };
                    let aliases = TYPE_ALIAS.iter().filter(|(k, _, to)| *k == legacy_key && to == legacy).map(|(_, from, _)| *from);
                    let bcp_aliases = BCP_TYPE_ALIAS.iter().filter(|(k, _, to)| *k == bcp_key && *to == bcp).map(|(_, from, _)| *from);
                    if [*legacy, bcp].into_iter().chain(aliases).chain(bcp_aliases).any(|x| x.eq_ignore_ascii_case(bcp_type)) {
                        found = Some(legacy);
                    }
                }
            }
        }
        if let Some(legacy) = found {
            return Some(legacy.to_string());
        }
        if (codepoints && is_special_codepoints(bcp_type))
            || (reorder_code && is_special_reorder_code(bcp_type))
            || (rg_key_value && is_special_rg_key_value(bcp_type))
        {
            return Some(bcp_type.to_ascii_lowercase());
        }
    }
    is_well_formed_legacy_type(bcp_type).then(|| bcp_type.to_ascii_lowercase())
}

/// every '-' separated subtag satisfies `ok` (and there is no empty one)
fn subtags_ok(s: &str, ok: impl Fn(&str) -> bool) -> bool {
    s.split('-').all(ok)
}

/// isSpecialTypeCodepoints()
fn is_special_codepoints(s: &str) -> bool {
    subtags_ok(s, |t| (4..=6).contains(&t.len()) && t.bytes().all(|c| c.is_ascii_hexdigit()))
}

/// isSpecialTypeReorderCode()
fn is_special_reorder_code(s: &str) -> bool {
    subtags_ok(s, |t| (3..=8).contains(&t.len()) && alpha(t))
}

/// isSpecialTypeRgKeyValue()
fn is_special_rg_key_value(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 6 && b[..2].iter().all(|c| c.is_ascii_alphabetic()) && b[2..].iter().all(|c| *c == b'Z' || *c == b'z')
}

/// isWellFormedLegacyType(): alphanumeric runs joined by '_', '/' or '-'
fn is_well_formed_legacy_type(s: &str) -> bool {
    !s.is_empty() && s.split(['_', '/', '-']).all(|t| !t.is_empty() && alnum(t))
}

/// the languages of ICU 57's lang bundles (ResourceBundle::getLocales('ICUDATA-lang')) and of its
/// aliases (in, iw, mo, no, sh, tl)
const ICU_LANG_LANGUAGES: &[&str] = &[
    "af", "agq", "ak", "am", "ar", "as", "asa", "ast", "az", "bas", "be", "bem", "bez", "bg", "bm", "bn", "bo", "br",
    "brx", "bs", "ca", "ce", "cgg", "chr", "cs", "cy", "da", "dav", "de", "dje", "dsb", "dua", "dyo", "dz", "ebu",
    "ee", "el", "en", "eo", "es", "et", "eu", "ewo", "fa", "ff", "fi", "fil", "fo", "fr", "fur", "fy", "ga", "gd",
    "gl", "gsw", "gu", "guz", "gv", "ha", "haw", "he", "hi", "hr", "hsb", "hu", "hy", "id", "ig", "ii", "is", "it",
    "ja", "jgo", "jmc", "ka", "kab", "kam", "kde", "kea", "khq", "ki", "kk", "kkj", "kl", "kln", "km", "kn", "ko",
    "kok", "ks", "ksb", "ksf", "ksh", "kw", "ky", "lag", "lb", "lg", "lkt", "ln", "lo", "lrc", "lt", "lu", "luo",
    "luy", "lv", "mas", "mer", "mfe", "mg", "mgh", "mgo", "mk", "ml", "mn", "mr", "ms", "mt", "mua", "my", "mzn",
    "naq", "nb", "nd", "ne", "nl", "nmg", "nn", "nnh", "nus", "nyn", "om", "or", "os", "pa", "pl", "ps", "pt", "qu",
    "rm", "rn", "ro", "rof", "ru", "rw", "rwk", "sah", "saq", "sbp", "se", "seh", "ses", "sg", "shi", "si", "sk", "sl",
    "smn", "sn", "so", "sq", "sr", "sv", "sw", "ta", "te", "teo", "th", "ti", "to", "tr", "twq", "tzm", "ug", "uk",
    "ur", "uz", "vai", "vi", "vun", "wae", "xog", "yav", "yi", "yo", "yue", "zgh", "zh", "zu", "in", "iw", "mo", "no",
    "sh", "tl",
];

// ### tables ###################################################################################

/// PHP intl LOC_GRANDFATHERED (locale_methods.c)
const PHP_GRANDFATHERED: &[&str] = &[
    "art-lojban", "cel-gaulish", "en-GB-oed", "i-ami", "i-bnn", "i-default", "i-enochian", "i-hak", "i-klingon", "i-lux",
    "i-mingo", "i-navajo", "i-pwn", "i-tao", "i-tay", "i-tsu", "no-bok", "no-nyn", "sgn-BE-FR", "sgn-BE-NL", "sgn-BR",
    "sgn-CH-DE", "sgn-CO", "sgn-DE", "sgn-DK", "sgn-ES", "sgn-FR", "sgn-GB", "sgn-GR", "sgn-IE", "sgn-IT", "sgn-JP",
    "sgn-MX", "sgn-NI", "sgn-NL", "sgn-NO", "sgn-PT", "sgn-SE", "sgn-US", "sgn-ZA", "zh-cmn", "zh-cmn-Hans",
    "zh-cmn-Hant", "zh-gan", "zh-guoyu", "zh-hakka", "zh-min", "zh-min-nan", "zh-wuu", "zh-xiang",
];

/// PHP intl LOC_PREFERRED_GRANDFATHERED (parallel to PHP_GRANDFATHERED)
const PHP_PREFERRED_GRANDFATHERED: &[Option<&str>] = &[
    Some("jbo"), None, Some("en-GB-oxendict"), Some("ami"), Some("bnn"), None, None, Some("hak"), Some("tlh"), Some("lb"),
    None, Some("nv"), Some("pwn"), Some("tao"), Some("tay"), Some("tsu"), Some("nb"), Some("nn"), Some("sfb"), Some("vgt"),
    Some("bzs"), Some("sgg"), Some("csn"), Some("gsg"), Some("dsl"), Some("ssp"), Some("fsl"), Some("bfi"), Some("gss"),
    Some("isg"), Some("ise"), Some("jsl"), Some("mfs"), Some("ncs"), Some("dse"), Some("nsl"), Some("psr"), Some("swl"),
    Some("ase"), Some("sfs"), Some("cmn"), Some("cmn-Hans"), Some("cmn-Hant"), Some("gan"), Some("cmn"), Some("hak"), None,
    Some("nan"), Some("wuu"), Some("hsn"),
];

/// ICU GRANDFATHERED (uloc_tag.c): grandfathered tag, preferred tag
const ULTAG_GRANDFATHERED: &[(&str, &str)] = &[
    ("art-lojban", "jbo"),
    ("cel-gaulish", "xtg-x-cel-gaulish"),
    ("en-GB-oed", "en-GB-x-oed"),
    ("i-ami", "ami"),
    ("i-bnn", "bnn"),
    ("i-default", "en-x-i-default"),
    ("i-enochian", "und-x-i-enochian"),
    ("i-hak", "hak"),
    ("i-klingon", "tlh"),
    ("i-lux", "lb"),
    ("i-mingo", "see-x-i-mingo"),
    ("i-navajo", "nv"),
    ("i-pwn", "pwn"),
    ("i-tao", "tao"),
    ("i-tay", "tay"),
    ("i-tsu", "tsu"),
    ("no-bok", "nb"),
    ("no-nyn", "nn"),
    ("sgn-be-fr", "sfb"),
    ("sgn-be-nl", "vgt"),
    ("sgn-ch-de", "sgg"),
    ("zh-guoyu", "cmn"),
    ("zh-hakka", "hak"),
    ("zh-min", "nan-x-zh-min"),
    ("zh-min-nan", "nan"),
    ("zh-xiang", "hsn"),
];

/// ICU DEPRECATED_LANGUAGES → REPLACEMENT_LANGUAGES (uloc.cpp)
const DEPRECATED_LANGUAGES: &[(&str, &str)] = &[("in", "id"), ("iw", "he"), ("ji", "yi"), ("jw", "jv")];

/// ICU DEPRECATED_COUNTRIES → REPLACEMENT_COUNTRIES (uloc.cpp)
const DEPRECATED_COUNTRIES: &[(&str, &str)] = &[
    ("AN", "CW"),
    ("BU", "MM"),
    ("CS", "RS"),
    ("DD", "DE"),
    ("DY", "BJ"),
    ("FX", "FR"),
    ("HV", "BF"),
    ("NH", "VU"),
    ("RH", "ZW"),
    ("SU", "RU"),
    ("TP", "TL"),
    ("UK", "GB"),
    ("VD", "VN"),
    ("YD", "YE"),
    ("YU", "RS"),
    ("ZR", "CD"),
];

/// ICU LANGUAGES_3 → LANGUAGES (uloc.cpp, in order: the first match wins)
const LANGUAGES_3: &[(&str, &str)] = &[
    ("aar", "aa"), ("abk", "ab"), ("ace", "ace"), ("ach", "ach"), ("ada", "ada"), ("ady", "ady"), ("ave", "ae"),
    ("aeb", "aeb"), ("afr", "af"), ("afh", "afh"), ("agq", "agq"), ("ain", "ain"), ("aka", "ak"), ("akk", "akk"),
    ("akz", "akz"), ("ale", "ale"), ("aln", "aln"), ("alt", "alt"), ("amh", "am"), ("arg", "an"), ("ang", "ang"),
    ("anp", "anp"), ("ara", "ar"), ("arc", "arc"), ("arn", "arn"), ("aro", "aro"), ("arp", "arp"), ("arq", "arq"),
    ("arw", "arw"), ("ary", "ary"), ("arz", "arz"), ("asm", "as"), ("asa", "asa"), ("ase", "ase"), ("ast", "ast"),
    ("ava", "av"), ("avk", "avk"), ("awa", "awa"), ("aym", "ay"), ("aze", "az"), ("bak", "ba"), ("bal", "bal"),
    ("ban", "ban"), ("bar", "bar"), ("bas", "bas"), ("bax", "bax"), ("bbc", "bbc"), ("bbj", "bbj"), ("bel", "be"),
    ("bej", "bej"), ("bem", "bem"), ("bew", "bew"), ("bez", "bez"), ("bfd", "bfd"), ("bfq", "bfq"), ("bul", "bg"),
    ("bgn", "bgn"), ("bho", "bho"), ("bis", "bi"), ("bik", "bik"), ("bin", "bin"), ("bjn", "bjn"), ("bkm", "bkm"),
    ("bla", "bla"), ("bam", "bm"), ("ben", "bn"), ("bod", "bo"), ("bpy", "bpy"), ("bqi", "bqi"), ("bre", "br"),
    ("bra", "bra"), ("brh", "brh"), ("brx", "brx"), ("bos", "bs"), ("bss", "bss"), ("bua", "bua"), ("bug", "bug"),
    ("bum", "bum"), ("byn", "byn"), ("byv", "byv"), ("cat", "ca"), ("cad", "cad"), ("car", "car"), ("cay", "cay"),
    ("cch", "cch"), ("che", "ce"), ("ceb", "ceb"), ("cgg", "cgg"), ("cha", "ch"), ("chb", "chb"), ("chg", "chg"),
    ("chk", "chk"), ("chm", "chm"), ("chn", "chn"), ("cho", "cho"), ("chp", "chp"), ("chr", "chr"), ("chy", "chy"),
    ("ckb", "ckb"), ("cos", "co"), ("cop", "cop"), ("cps", "cps"), ("cre", "cr"), ("crh", "crh"), ("ces", "cs"),
    ("csb", "csb"), ("chu", "cu"), ("chv", "cv"), ("cym", "cy"), ("dan", "da"), ("dak", "dak"), ("dar", "dar"),
    ("dav", "dav"), ("deu", "de"), ("del", "del"), ("den", "den"), ("dgr", "dgr"), ("din", "din"), ("dje", "dje"),
    ("doi", "doi"), ("dsb", "dsb"), ("dtp", "dtp"), ("dua", "dua"), ("dum", "dum"), ("div", "dv"), ("dyo", "dyo"),
    ("dyu", "dyu"), ("dzo", "dz"), ("dzg", "dzg"), ("ebu", "ebu"), ("ewe", "ee"), ("efi", "efi"), ("egl", "egl"),
    ("egy", "egy"), ("eka", "eka"), ("ell", "el"), ("elx", "elx"), ("eng", "en"), ("enm", "enm"), ("epo", "eo"),
    ("spa", "es"), ("esu", "esu"), ("est", "et"), ("eus", "eu"), ("ewo", "ewo"), ("ext", "ext"), ("fas", "fa"),
    ("fan", "fan"), ("fat", "fat"), ("ful", "ff"), ("fin", "fi"), ("fil", "fil"), ("fit", "fit"), ("fij", "fj"),
    ("fao", "fo"), ("fon", "fon"), ("fra", "fr"), ("frc", "frc"), ("frm", "frm"), ("fro", "fro"), ("frp", "frp"),
    ("frr", "frr"), ("frs", "frs"), ("fur", "fur"), ("fry", "fy"), ("gle", "ga"), ("gaa", "gaa"), ("gag", "gag"),
    ("gan", "gan"), ("gay", "gay"), ("gba", "gba"), ("gbz", "gbz"), ("gla", "gd"), ("gez", "gez"), ("gil", "gil"),
    ("glg", "gl"), ("glk", "glk"), ("gmh", "gmh"), ("grn", "gn"), ("goh", "goh"), ("gom", "gom"), ("gon", "gon"),
    ("gor", "gor"), ("got", "got"), ("grb", "grb"), ("grc", "grc"), ("gsw", "gsw"), ("guj", "gu"), ("guc", "guc"),
    ("gur", "gur"), ("guz", "guz"), ("glv", "gv"), ("gwi", "gwi"), ("hau", "ha"), ("hai", "hai"), ("hak", "hak"),
    ("haw", "haw"), ("heb", "he"), ("hin", "hi"), ("hif", "hif"), ("hil", "hil"), ("hit", "hit"), ("hmn", "hmn"),
    ("hmo", "ho"), ("hrv", "hr"), ("hsb", "hsb"), ("hsn", "hsn"), ("hat", "ht"), ("hun", "hu"), ("hup", "hup"),
    ("hye", "hy"), ("her", "hz"), ("ina", "ia"), ("iba", "iba"), ("ibb", "ibb"), ("ind", "id"), ("ile", "ie"),
    ("ibo", "ig"), ("iii", "ii"), ("ipk", "ik"), ("ilo", "ilo"), ("inh", "inh"), ("ido", "io"), ("isl", "is"),
    ("ita", "it"), ("iku", "iu"), ("izh", "izh"), ("jpn", "ja"), ("jam", "jam"), ("jbo", "jbo"), ("jgo", "jgo"),
    ("jmc", "jmc"), ("jpr", "jpr"), ("jrb", "jrb"), ("jut", "jut"), ("jav", "jv"), ("kat", "ka"), ("kaa", "kaa"),
    ("kab", "kab"), ("kac", "kac"), ("kaj", "kaj"), ("kam", "kam"), ("kaw", "kaw"), ("kbd", "kbd"), ("kbl", "kbl"),
    ("kcg", "kcg"), ("kde", "kde"), ("kea", "kea"), ("ken", "ken"), ("kfo", "kfo"), ("kon", "kg"), ("kgp", "kgp"),
    ("kha", "kha"), ("kho", "kho"), ("khq", "khq"), ("khw", "khw"), ("kik", "ki"), ("kiu", "kiu"), ("kua", "kj"),
    ("kaz", "kk"), ("kkj", "kkj"), ("kal", "kl"), ("kln", "kln"), ("khm", "km"), ("kmb", "kmb"), ("kan", "kn"),
    ("kor", "ko"), ("koi", "koi"), ("kok", "kok"), ("kos", "kos"), ("kpe", "kpe"), ("kau", "kr"), ("krc", "krc"),
    ("kri", "kri"), ("krj", "krj"), ("krl", "krl"), ("kru", "kru"), ("kas", "ks"), ("ksb", "ksb"), ("ksf", "ksf"),
    ("ksh", "ksh"), ("kur", "ku"), ("kum", "kum"), ("kut", "kut"), ("kom", "kv"), ("cor", "kw"), ("kir", "ky"),
    ("lat", "la"), ("lad", "lad"), ("lag", "lag"), ("lah", "lah"), ("lam", "lam"), ("ltz", "lb"), ("lez", "lez"),
    ("lfn", "lfn"), ("lug", "lg"), ("lim", "li"), ("lij", "lij"), ("liv", "liv"), ("lkt", "lkt"), ("lmo", "lmo"),
    ("lin", "ln"), ("lao", "lo"), ("lol", "lol"), ("loz", "loz"), ("lrc", "lrc"), ("lit", "lt"), ("ltg", "ltg"),
    ("lub", "lu"), ("lua", "lua"), ("lui", "lui"), ("lun", "lun"), ("luo", "luo"), ("lus", "lus"), ("luy", "luy"),
    ("lav", "lv"), ("lzh", "lzh"), ("lzz", "lzz"), ("mad", "mad"), ("maf", "maf"), ("mag", "mag"), ("mai", "mai"),
    ("mak", "mak"), ("man", "man"), ("mas", "mas"), ("mde", "mde"), ("mdf", "mdf"), ("mdh", "mdh"), ("mdr", "mdr"),
    ("men", "men"), ("mer", "mer"), ("mfe", "mfe"), ("mlg", "mg"), ("mga", "mga"), ("mgh", "mgh"), ("mgo", "mgo"),
    ("mah", "mh"), ("mri", "mi"), ("mic", "mic"), ("min", "min"), ("mis", "mis"), ("mkd", "mk"), ("mal", "ml"),
    ("mon", "mn"), ("mnc", "mnc"), ("mni", "mni"), ("moh", "moh"), ("mos", "mos"), ("mar", "mr"), ("mrj", "mrj"),
    ("msa", "ms"), ("mlt", "mt"), ("mua", "mua"), ("mul", "mul"), ("mus", "mus"), ("mwl", "mwl"), ("mwr", "mwr"),
    ("mwv", "mwv"), ("mya", "my"), ("mye", "mye"), ("myv", "myv"), ("mzn", "mzn"), ("nau", "na"), ("nan", "nan"),
    ("nap", "nap"), ("naq", "naq"), ("nob", "nb"), ("nde", "nd"), ("nds", "nds"), ("nep", "ne"), ("new", "new"),
    ("ndo", "ng"), ("nia", "nia"), ("niu", "niu"), ("njo", "njo"), ("nld", "nl"), ("nmg", "nmg"), ("nno", "nn"),
    ("nnh", "nnh"), ("nor", "no"), ("nog", "nog"), ("non", "non"), ("nov", "nov"), ("nqo", "nqo"), ("nbl", "nr"),
    ("nso", "nso"), ("nus", "nus"), ("nav", "nv"), ("nwc", "nwc"), ("nya", "ny"), ("nym", "nym"), ("nyn", "nyn"),
    ("nyo", "nyo"), ("nzi", "nzi"), ("oci", "oc"), ("oji", "oj"), ("orm", "om"), ("ori", "or"), ("oss", "os"),
    ("osa", "osa"), ("ota", "ota"), ("pan", "pa"), ("pag", "pag"), ("pal", "pal"), ("pam", "pam"), ("pap", "pap"),
    ("pau", "pau"), ("pcd", "pcd"), ("pdc", "pdc"), ("pdt", "pdt"), ("peo", "peo"), ("pfl", "pfl"), ("phn", "phn"),
    ("pli", "pi"), ("pol", "pl"), ("pms", "pms"), ("pnt", "pnt"), ("pon", "pon"), ("prg", "prg"), ("pro", "pro"),
    ("pus", "ps"), ("por", "pt"), ("que", "qu"), ("quc", "quc"), ("qug", "qug"), ("raj", "raj"), ("rap", "rap"),
    ("rar", "rar"), ("rgn", "rgn"), ("rif", "rif"), ("roh", "rm"), ("run", "rn"), ("ron", "ro"), ("rof", "rof"),
    ("rom", "rom"), ("rtm", "rtm"), ("rus", "ru"), ("rue", "rue"), ("rug", "rug"), ("rup", "rup"), ("kin", "rw"),
    ("rwk", "rwk"), ("san", "sa"), ("sad", "sad"), ("sah", "sah"), ("sam", "sam"), ("saq", "saq"), ("sas", "sas"),
    ("sat", "sat"), ("saz", "saz"), ("sba", "sba"), ("sbp", "sbp"), ("srd", "sc"), ("scn", "scn"), ("sco", "sco"),
    ("snd", "sd"), ("sdc", "sdc"), ("sdh", "sdh"), ("sme", "se"), ("see", "see"), ("seh", "seh"), ("sei", "sei"),
    ("sel", "sel"), ("ses", "ses"), ("sag", "sg"), ("sga", "sga"), ("sgs", "sgs"), ("shi", "shi"), ("shn", "shn"),
    ("shu", "shu"), ("sin", "si"), ("sid", "sid"), ("slk", "sk"), ("slv", "sl"), ("sli", "sli"), ("sly", "sly"),
    ("smo", "sm"), ("sma", "sma"), ("smj", "smj"), ("smn", "smn"), ("sms", "sms"), ("sna", "sn"), ("snk", "snk"),
    ("som", "so"), ("sog", "sog"), ("sqi", "sq"), ("srp", "sr"), ("srn", "srn"), ("srr", "srr"), ("ssw", "ss"),
    ("ssy", "ssy"), ("sot", "st"), ("stq", "stq"), ("sun", "su"), ("suk", "suk"), ("sus", "sus"), ("sux", "sux"),
    ("swe", "sv"), ("swa", "sw"), ("swb", "swb"), ("swc", "swc"), ("syc", "syc"), ("syr", "syr"), ("szl", "szl"),
    ("tam", "ta"), ("tcy", "tcy"), ("tel", "te"), ("tem", "tem"), ("teo", "teo"), ("ter", "ter"), ("tet", "tet"),
    ("tgk", "tg"), ("tha", "th"), ("tir", "ti"), ("tig", "tig"), ("tiv", "tiv"), ("tuk", "tk"), ("tkl", "tkl"),
    ("tkr", "tkr"), ("tgl", "tl"), ("tlh", "tlh"), ("tli", "tli"), ("tly", "tly"), ("tmh", "tmh"), ("tsn", "tn"),
    ("ton", "to"), ("tog", "tog"), ("tpi", "tpi"), ("tur", "tr"), ("tru", "tru"), ("trv", "trv"), ("tso", "ts"),
    ("tsd", "tsd"), ("tsi", "tsi"), ("tat", "tt"), ("ttt", "ttt"), ("tum", "tum"), ("tvl", "tvl"), ("twi", "tw"),
    ("twq", "twq"), ("tah", "ty"), ("tyv", "tyv"), ("tzm", "tzm"), ("udm", "udm"), ("uig", "ug"), ("uga", "uga"),
    ("ukr", "uk"), ("umb", "umb"), ("und", "und"), ("urd", "ur"), ("uzb", "uz"), ("vai", "vai"), ("ven", "ve"),
    ("vec", "vec"), ("vep", "vep"), ("vie", "vi"), ("vls", "vls"), ("vmf", "vmf"), ("vol", "vo"), ("vot", "vot"),
    ("vro", "vro"), ("vun", "vun"), ("wln", "wa"), ("wae", "wae"), ("wal", "wal"), ("war", "war"), ("was", "was"),
    ("wbp", "wbp"), ("wol", "wo"), ("wuu", "wuu"), ("xal", "xal"), ("xho", "xh"), ("xmf", "xmf"), ("xog", "xog"),
    ("yao", "yao"), ("yap", "yap"), ("yav", "yav"), ("ybb", "ybb"), ("yid", "yi"), ("yor", "yo"), ("yrl", "yrl"),
    ("yue", "yue"), ("zha", "za"), ("zap", "zap"), ("zbl", "zbl"), ("zea", "zea"), ("zen", "zen"), ("zgh", "zgh"),
    ("zho", "zh"), ("zul", "zu"), ("zun", "zun"), ("zxx", "zxx"), ("zza", "zza"), ("ind", "in"), ("heb", "iw"),
    ("yid", "ji"), ("jaw", "jw"), ("srp", "sh"),
];

/// ICU COUNTRIES_3 → COUNTRIES (uloc.cpp, in order: the first match wins)
const COUNTRIES_3: &[(&str, &str)] = &[
    ("AND", "AD"), ("ARE", "AE"), ("AFG", "AF"), ("ATG", "AG"), ("AIA", "AI"), ("ALB", "AL"), ("ARM", "AM"),
    ("AGO", "AO"), ("ATA", "AQ"), ("ARG", "AR"), ("ASM", "AS"), ("AUT", "AT"), ("AUS", "AU"), ("ABW", "AW"),
    ("ALA", "AX"), ("AZE", "AZ"), ("BIH", "BA"), ("BRB", "BB"), ("BGD", "BD"), ("BEL", "BE"), ("BFA", "BF"),
    ("BGR", "BG"), ("BHR", "BH"), ("BDI", "BI"), ("BEN", "BJ"), ("BLM", "BL"), ("BMU", "BM"), ("BRN", "BN"),
    ("BOL", "BO"), ("BES", "BQ"), ("BRA", "BR"), ("BHS", "BS"), ("BTN", "BT"), ("BVT", "BV"), ("BWA", "BW"),
    ("BLR", "BY"), ("BLZ", "BZ"), ("CAN", "CA"), ("CCK", "CC"), ("COD", "CD"), ("CAF", "CF"), ("COG", "CG"),
    ("CHE", "CH"), ("CIV", "CI"), ("COK", "CK"), ("CHL", "CL"), ("CMR", "CM"), ("CHN", "CN"), ("COL", "CO"),
    ("CRI", "CR"), ("CUB", "CU"), ("CPV", "CV"), ("CUW", "CW"), ("CXR", "CX"), ("CYP", "CY"), ("CZE", "CZ"),
    ("DEU", "DE"), ("DJI", "DJ"), ("DNK", "DK"), ("DMA", "DM"), ("DOM", "DO"), ("DZA", "DZ"), ("ECU", "EC"),
    ("EST", "EE"), ("EGY", "EG"), ("ESH", "EH"), ("ERI", "ER"), ("ESP", "ES"), ("ETH", "ET"), ("FIN", "FI"),
    ("FJI", "FJ"), ("FLK", "FK"), ("FSM", "FM"), ("FRO", "FO"), ("FRA", "FR"), ("GAB", "GA"), ("GBR", "GB"),
    ("GRD", "GD"), ("GEO", "GE"), ("GUF", "GF"), ("GGY", "GG"), ("GHA", "GH"), ("GIB", "GI"), ("GRL", "GL"),
    ("GMB", "GM"), ("GIN", "GN"), ("GLP", "GP"), ("GNQ", "GQ"), ("GRC", "GR"), ("SGS", "GS"), ("GTM", "GT"),
    ("GUM", "GU"), ("GNB", "GW"), ("GUY", "GY"), ("HKG", "HK"), ("HMD", "HM"), ("HND", "HN"), ("HRV", "HR"),
    ("HTI", "HT"), ("HUN", "HU"), ("IDN", "ID"), ("IRL", "IE"), ("ISR", "IL"), ("IMN", "IM"), ("IND", "IN"),
    ("IOT", "IO"), ("IRQ", "IQ"), ("IRN", "IR"), ("ISL", "IS"), ("ITA", "IT"), ("JEY", "JE"), ("JAM", "JM"),
    ("JOR", "JO"), ("JPN", "JP"), ("KEN", "KE"), ("KGZ", "KG"), ("KHM", "KH"), ("KIR", "KI"), ("COM", "KM"),
    ("KNA", "KN"), ("PRK", "KP"), ("KOR", "KR"), ("KWT", "KW"), ("CYM", "KY"), ("KAZ", "KZ"), ("LAO", "LA"),
    ("LBN", "LB"), ("LCA", "LC"), ("LIE", "LI"), ("LKA", "LK"), ("LBR", "LR"), ("LSO", "LS"), ("LTU", "LT"),
    ("LUX", "LU"), ("LVA", "LV"), ("LBY", "LY"), ("MAR", "MA"), ("MCO", "MC"), ("MDA", "MD"), ("MNE", "ME"),
    ("MAF", "MF"), ("MDG", "MG"), ("MHL", "MH"), ("MKD", "MK"), ("MLI", "ML"), ("MMR", "MM"), ("MNG", "MN"),
    ("MAC", "MO"), ("MNP", "MP"), ("MTQ", "MQ"), ("MRT", "MR"), ("MSR", "MS"), ("MLT", "MT"), ("MUS", "MU"),
    ("MDV", "MV"), ("MWI", "MW"), ("MEX", "MX"), ("MYS", "MY"), ("MOZ", "MZ"), ("NAM", "NA"), ("NCL", "NC"),
    ("NER", "NE"), ("NFK", "NF"), ("NGA", "NG"), ("NIC", "NI"), ("NLD", "NL"), ("NOR", "NO"), ("NPL", "NP"),
    ("NRU", "NR"), ("NIU", "NU"), ("NZL", "NZ"), ("OMN", "OM"), ("PAN", "PA"), ("PER", "PE"), ("PYF", "PF"),
    ("PNG", "PG"), ("PHL", "PH"), ("PAK", "PK"), ("POL", "PL"), ("SPM", "PM"), ("PCN", "PN"), ("PRI", "PR"),
    ("PSE", "PS"), ("PRT", "PT"), ("PLW", "PW"), ("PRY", "PY"), ("QAT", "QA"), ("REU", "RE"), ("ROU", "RO"),
    ("SRB", "RS"), ("RUS", "RU"), ("RWA", "RW"), ("SAU", "SA"), ("SLB", "SB"), ("SYC", "SC"), ("SDN", "SD"),
    ("SWE", "SE"), ("SGP", "SG"), ("SHN", "SH"), ("SVN", "SI"), ("SJM", "SJ"), ("SVK", "SK"), ("SLE", "SL"),
    ("SMR", "SM"), ("SEN", "SN"), ("SOM", "SO"), ("SUR", "SR"), ("SSD", "SS"), ("STP", "ST"), ("SLV", "SV"),
    ("SXM", "SX"), ("SYR", "SY"), ("SWZ", "SZ"), ("TCA", "TC"), ("TCD", "TD"), ("ATF", "TF"), ("TGO", "TG"),
    ("THA", "TH"), ("TJK", "TJ"), ("TKL", "TK"), ("TLS", "TL"), ("TKM", "TM"), ("TUN", "TN"), ("TON", "TO"),
    ("TUR", "TR"), ("TTO", "TT"), ("TUV", "TV"), ("TWN", "TW"), ("TZA", "TZ"), ("UKR", "UA"), ("UGA", "UG"),
    ("UMI", "UM"), ("USA", "US"), ("URY", "UY"), ("UZB", "UZ"), ("VAT", "VA"), ("VCT", "VC"), ("VEN", "VE"),
    ("VGB", "VG"), ("VIR", "VI"), ("VNM", "VN"), ("VUT", "VU"), ("WLF", "WF"), ("WSM", "WS"), ("YEM", "YE"),
    ("MYT", "YT"), ("ZAF", "ZA"), ("ZMB", "ZM"), ("ZWE", "ZW"), ("ANT", "AN"), ("BUR", "BU"), ("SCG", "CS"),
    ("FXX", "FX"), ("ROM", "RO"), ("SUN", "SU"), ("TMP", "TP"), ("YMD", "YD"), ("YUG", "YU"), ("ZAR", "ZR"),
];

#[cfg(test)]
mod tests {
    use super::Locale;

    #[test]
    fn display_name_like_php() {
        // expected values from PHP intl Locale::getDisplayName() (ICU 57.2)
        let cases = [
            ("en_US", "en_US", "English (United States)"),
            ("en_US", "nl_NL", "Engels (Verenigde Staten)"),
            ("en_US", "ja", "英語 (アメリカ合衆国)"),
            ("en_US", "zh_CN", "英文（美国）"),
            ("zh_Hant_TW", "ja", "中国語 (繁体字、台湾)"),
            ("zh_Hant_TW", "zh_CN", "中文（繁体、台湾）"),
            ("en_US_POSIX", "en_US", "English (United States, Computer)"),
            ("en_US_POSIX", "nl_NL", "Engels (Verenigde Staten, Computer)"),
            ("", "zh_CN", "英文（美国、电脑）"),
            ("_US", "nl_NL", "Verenigde Staten"),
            ("EN_us", "ja", "英語 (アメリカ合衆国)"),
            ("xx_ZZ", "nl_NL", "xx (onbekend gebied)"),
            ("und_US", "en_US", "Unknown Language (United States)"),
            ("abc", "en_US", "abc"),
            ("en__POSIX", "en_US", "English (Computer)"),
            ("nl_nl_abc", "zh_CN", "荷兰文（荷兰、ABC）"),
            ("nl_NL_ABC_DEF", "en_US", "Dutch (Netherlands, ABC_DEF)"),
            ("nl.utf8", "nl_NL", "Nederlands"),
            ("de__1901", "en_US", "German (Traditional German orthography)"),
            ("nl_Abcd_NL", "en_US", "Dutch (Abcd, Netherlands)"),
            ("nl_1", "en_US", "Dutch (1)"),
            ("_", "en_US", ""),
            ("iw", "en_US", "Hebrew"),
            ("nl_BU", "en_US", "Dutch (Myanmar [Burma])"),
            ("nl_CD", "zh_CN", "荷兰文（刚果［金］）"),
            ("nb_NL", "ja", "ノルウェー語(ブークモール) (オランダ)"),
            ("es_419", "nl_NL", "Spaans (Latijns-Amerika)"),
            ("de@currency=EUR;collation=phonebook", "en_US", "German (Sort Order=Phonebook Sort Order, Currency=Euro)"),
            ("de@currency=eur", "nl_NL", "Duits (valuta=eur)"),
            ("deu_DEU@collation=phonebook", "en_US", "German (Germany, Sort Order=Phonebook Sort Order)"),
            ("x-foo", "en_US", "x-foo (Private-Use=foo)"),
            ("nl-NL-x-foo-bar", "nl_NL", "Nederlands (Nederland, Privégebruik=foo-bar)"),
            ("nl-NL-POSIX-x-foo", "en_US", "Dutch (Netherlands, POSIX_POSIX, Private-Use=foo)"),
            ("nl-NL-u-ca-buddhist", "en_US", "Dutch (Netherlands, Calendar=Buddhist Calendar)"),
            ("nl-u-va-posix", "en_US", "Dutch (Computer)"),
            ("nl-u-tz-usnyc", "en_US", "Dutch (Time Zone=America/New_York)"),
            ("nl-u-attr-ca-gregory", "en_US", "Dutch (attribute=attr, Calendar=Gregorian Calendar)"),
            ("i-klingon", "en_US", "i-klingon"),
            ("nl-NL-abc-a-foo", "en_US", "Dutch (Netherlands)"),
        ];
        for (locale, in_locale, expected) in cases {
            assert_eq!(Locale::get_display_name(locale, in_locale).as_deref(), Some(expected), "{locale} in {in_locale}");
        }
        assert_eq!(Locale::get_display_name("de@currency", "en_US"), None);
        assert_eq!(Locale::get_display_name("de@;currency=EUR", "en_US"), None);
        assert_eq!(Locale::get_display_language("i-klingon", "en_US").as_deref(), Some("Klingon"));
        assert_eq!(Locale::get_display_region("i-klingon", "en_US"), None);
        // the display locale: an alias, root (codes) and the default locale of an unknown one
        assert_eq!(Locale::get_display_name("de_DE_POSIX", "zh_Hant_TW").as_deref(), Some("德文（德國，電腦）"));
        assert_eq!(Locale::get_display_name("nl_Hant_NL", "").as_deref(), Some("nl (Hant, NL)"));
        assert_eq!(Locale::get_display_name("de_DE", "x-a").as_deref(), Some("de (DE)"));
        assert_eq!(Locale::get_display_script("zh_Hant", "en").as_deref(), Some("Traditional Han"));
        assert_eq!(Locale::get_display_script("zh_Hant", "xx").as_deref(), Some("Traditional"));
        assert_eq!(Locale::get_display_name("eng_USA_POSIX", "en_US").as_deref(), Some("English (United States)"));
    }

    #[test]
    fn display_name_of_configured_locales_in_english() {
        // IntlLocales::localeName() of every configured locale in en_US (verified ICU names)
        for (locale, _) in crate::view::intl_locales::LOCALES {
            let expected = crate::view::intl_locales::locale_name(locale).unwrap();
            assert_eq!(Locale::get_display_name(locale, "en_US").as_deref(), Some(expected), "{locale}");
        }
    }

    /// SS_DISPLAY_NAMES_TSV: lines `locale \t inLocale \t getDisplayName \t getDisplayLanguage
    /// \t getDisplayRegion \t getDisplayScript \t getDisplayVariant` from PHP intl (false as `<false>`)
    #[test]
    #[ignore]
    fn display_names_like_php_tsv() {
        let Ok(path) = std::env::var("SS_DISPLAY_NAMES_TSV") else { return };
        let (mut ok, mut bad) = (0, 0);
        let show = |v: Option<String>| v.unwrap_or_else(|| "<false>".into());
        for line in std::fs::read_to_string(path).unwrap().lines() {
            let f: Vec<&str> = line.split('\t').collect();
            let (l, d) = (f[0], f[1]);
            let got = [
                show(Locale::get_display_name(l, d)),
                show(Locale::get_display_language(l, d)),
                show(Locale::get_display_region(l, d)),
                show(Locale::get_display_script(l, d)),
                show(Locale::get_display_variant(l, d)),
            ];
            if got.iter().zip(&f[2..]).all(|(g, e)| g == e) {
                ok += 1;
            } else {
                bad += 1;
                println!("DIFF {l:?} in {d}: {got:?} php {:?}", &f[2..]);
            }
        }
        println!("ok {ok} diff {bad}");
    }
}
