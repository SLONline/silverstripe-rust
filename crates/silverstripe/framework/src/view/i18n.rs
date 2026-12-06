//! i18n – port of SilverStripe\i18n\i18n + SymfonyMessageProvider (Symfony Translator with
//! ModuleYamlLoader) and the ICU locale data used by DBDate / DBDatetime.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use super::locale_data::LOCALES;

/// ICU data of one locale (generated from PHP intl, see `testdata/gen_locale_data.php`).
pub struct LocaleData {
    /// the locale code, e.g. `en_US`
    pub locale: &'static str,
    /// date patterns for FULL, LONG, MEDIUM, SHORT (time NONE)
    pub date: [&'static str; 4],
    /// date patterns FULL..SHORT with time SHORT
    pub datetime: [&'static str; 4],
    /// time MEDIUM, date NONE
    pub time_medium: &'static str,
    /// time SHORT, date NONE
    pub time_short: &'static str,
    /// month names, wide format (January first)
    pub month_wide: [&'static str; 12],
    /// month names, abbreviated format
    pub month_abbr: [&'static str; 12],
    /// month names, wide stand-alone form
    pub month_wide_sa: [&'static str; 12],
    /// month names, abbreviated stand-alone form
    pub month_abbr_sa: [&'static str; 12],
    /// Sunday first
    pub day_wide: [&'static str; 7],
    /// day names, abbreviated format (Sunday first)
    pub day_abbr: [&'static str; 7],
    /// day names, wide stand-alone form (Sunday first)
    pub day_wide_sa: [&'static str; 7],
    /// day names, abbreviated stand-alone form (Sunday first)
    pub day_abbr_sa: [&'static str; 7],
    /// the AM and PM markers
    pub ampm: [&'static str; 2],
    /// NumberFormatter::ORDINAL for 1..=31
    pub ordinals: [&'static str; 31],
    /// NumberFormatter::CURRENCY symbols and grouping
    pub number: NumberSymbols,
    /// NumberFormatter::CURRENCY affixes for common currencies
    pub currencies: &'static [CurrencyFormat],
    /// The display names below are '' where ICU has none (and shows the code itself).
    /// Locale::getDisplayLanguage() of every `LANGUAGE_CODES` entry
    pub languages: &'static [&'static str],
    /// Locale::getDisplayRegion() of every `REGION_CODES` entry
    pub regions: &'static [&'static str],
    /// Locale::getDisplayScript() of every `SCRIPT_CODES` entry
    pub scripts: &'static [&'static str],
    /// the script names Locale::getDisplayName() uses (of every `SCRIPT_CODES` entry)
    pub scripts_in_context: &'static [&'static str],
    /// Locale::getDisplayVariant() of every `VARIANT_CODES` entry
    pub variants: &'static [&'static str],
    /// the keyword names of the display names ("Keys") of every `KEY_CODES` entry
    pub keys: &'static [&'static str],
    /// the keyword value names ("Types") of every `TYPE_CODES` entry
    pub types: &'static [&'static str],
    /// the currency names ("Currencies") of every `CURRENCY_CODES` entry
    pub currency_names: &'static [&'static str],
    /// localeDisplayPattern: the pattern ("{0} ({1})") and the separator of the parts ("{0}, {1}")
    pub display_pattern: (&'static str, &'static str),
}

/// Monetary separators, digit zero and grouping sizes of a locale
pub struct NumberSymbols {
    /// monetary decimal separator
    pub decimal: &'static str,
    /// monetary grouping (thousands) separator
    pub group: &'static str,
    /// digit zero (native digits, e.g. Arabic)
    pub zero: &'static str,
    /// primary grouping size (0 = no grouping)
    pub group1: u8,
    /// secondary grouping size (0 = same as the primary one)
    pub group2: u8,
}

/// How a currency is written around the formatted number in a locale
pub struct CurrencyFormat {
    /// ISO code; "" is the locale's own default (NumberFormatter::create($locale) without currency)
    pub code: &'static str,
    /// NumberFormatter::CURRENCY_SYMBOL
    pub symbol: &'static str,
    /// fraction digits of the currency
    pub digits: u8,
    /// (prefix, suffix) of a positive amount
    pub pos: (&'static str, &'static str),
    /// (prefix, suffix) of a negative amount
    pub neg: (&'static str, &'static str),
}

/// IntlDateFormatter style constants (FULL = 0 … SHORT = 3)
#[derive(Clone, Copy)]
pub enum DateStyle {
    /// `IntlDateFormatter::FULL`
    Full = 0,
    /// `IntlDateFormatter::LONG`
    Long = 1,
    /// `IntlDateFormatter::MEDIUM`
    Medium = 2,
    /// `IntlDateFormatter::SHORT`
    Short = 3,
}

/// ICU locale lookup: exact locale, then its language, then en_US (ICU root fallback is English).
pub fn locale_data(locale: &str) -> &'static LocaleData {
    let norm = locale.replace('-', "_");
    if let Some(d) = LOCALES.iter().find(|d| d.locale == norm) {
        return d;
    }
    let lang = lang_from_locale(&norm);
    LOCALES
        .iter()
        .find(|d| d.locale == lang)
        .unwrap_or_else(|| LOCALES.iter().find(|d| d.locale == "en_US").unwrap())
}

/// IntlLocales::langFromLocale
pub fn lang_from_locale(locale: &str) -> &str {
    let l = locale.split(['_', '-']).next().unwrap_or(locale);
    l
}

/// Message catalogue of one locale (`Entity.KEY` → message, plurals pipe-delimited).
type Catalogue = HashMap<String, String>;

/// Symfony Translator configured as in framework/_config/i18n.yml (fallback locale `en`).
pub struct Translator {
    /// the locale the translator was loaded for
    pub locale: String,
    /// catalogues in fallback order: locale, its language, then `en`
    chain: Vec<Catalogue>,
    /// Sources::getLangDirs() the catalogues were loaded from
    pub dirs: Vec<PathBuf>,
}

impl Default for Translator {
    fn default() -> Self {
        Translator { locale: "en_US".into(), chain: vec![], dirs: vec![] }
    }
}

impl Translator {
    /// Load `lang/<locale>.yml` and `lang/<lang>.yml` of every source dir (earlier dirs win,
    /// like ModuleYamlLoader), plus the `en` fallback catalogue.
    pub fn load(locale: &str, dirs: &[PathBuf]) -> Self {
        let mut order: Vec<String> = vec![];
        // Symfony fallback chain: en_GB -> en -> fallback locales ['en']
        let mut push = |l: &str| {
            if !order.iter().any(|x| x == l) {
                order.push(l.to_string());
            }
        };
        push(locale);
        push(lang_from_locale(locale));
        push("en");
        let chain = order.iter().map(|l| load_catalogue(l, dirs)).collect();
        Translator { locale: locale.to_string(), chain, dirs: dirs.to_vec() }
    }

    fn lookup(&self, id: &str) -> Option<&str> {
        self.chain.iter().find_map(|c| c.get(id)).map(|s| s.as_str())
    }

    /// Translator::trans($id, $parameters): the message of the id (or the id itself), its plural form
    /// for `%count%`, then the parameters replaced
    pub fn trans(&self, id: &str, params: &[(String, String)]) -> String {
        if id.is_empty() {
            return String::new();
        }
        let msg = self.lookup(id).unwrap_or(id);
        format_message(msg, params, &self.locale)
    }

    /// i18n::_t($entity, $default, $injection) – injection values are already strings: the plural
    /// check of i18n::_t(), then SymfonyMessageProvider::translate() / pluralise() with this translator
    pub fn t(&self, entity: &str, default: &str, injection: &[(&str, String)]) -> String {
        let count = injection.iter().find(|(k, _)| *k == "count").map(|(_, v)| v.as_str());
        // plural only when the default (if given) is a valid "one|other" string
        let is_plural = count.is_some() && (default.is_empty() || !parse_plurals(default).is_empty());
        let mut params = crate::i18n::messages::symfony::symfony_message_provider::SymfonyMessageProvider::template_injection(injection);
        if is_plural {
            params.push(("%count%".into(), count.unwrap().to_string()));
        }
        let result = self.trans(entity, &params);
        if result == entity {
            return self.trans(default, &params);
        }
        result
    }
}

/// i18n::parse_plurals – `{count}` default with as many `|` parts as default_plurals (one, other)
fn parse_plurals(s: &str) -> Vec<&str> {
    if s.contains('|') && s.contains("{count}") {
        let v: Vec<&str> = s.split('|').collect();
        if v.len() == 2 {
            return v;
        }
    }
    vec![]
}

/// Translator::addResource('ss', $sourceDirs, $locale): ModuleYamlLoader over the lang dirs
fn load_catalogue(locale: &str, dirs: &[PathBuf]) -> Catalogue {
    let lang_dirs: Vec<PathBuf> = dirs.iter().map(|d| d.join("lang")).collect();
    crate::i18n::messages::symfony::module_yaml_loader::ModuleYamlLoader::default().load(&lang_dirs, locale).into_iter().collect()
}

/// TranslatorTrait::trans – `%count%` plural selection, then strtr() of the parameters.
fn format_message(msg: &str, params: &[(String, String)], locale: &str) -> String {
    let count = params.iter().find(|(k, _)| k == "%count%").map(|(_, v)| v.as_str());
    let number = count.and_then(php_numeric);
    let Some(number) = number else { return strtr(msg, params) };

    let parts: Vec<String> = if !msg.is_empty() && msg.bytes().all(|b| b == b'|') {
        msg.split('|').map(|s| s.to_string()).collect()
    } else {
        split_plural_parts(msg)
    };
    let interval = regex_interval();
    let mut standard: Vec<String> = vec![];
    for part in &parts {
        let part = part.replace("||", "|");
        let part = part.trim();
        if let Some(c) = interval.captures(part) {
            let message = c.name("message").map(|m| m.as_str()).unwrap_or("");
            if let Some(set) = c.name("set") {
                for n in set.as_str().split(',') {
                    if n.trim().parse::<f64>().is_ok_and(|n| n == number) {
                        return strtr(message, params);
                    }
                }
            } else {
                let l = &c["left"];
                let r = &c["right"];
                let left = if l == "-Inf" { f64::NEG_INFINITY } else { l.parse().unwrap_or(0.0) };
                let right = r.trim_start_matches('+').parse::<f64>().ok().filter(|_| !r.ends_with("Inf")).unwrap_or(f64::INFINITY);
                let lok = if &c["ld"] == "[" { number >= left } else { number > left };
                let rok = if &c["rd"] == "]" { number <= right } else { number < right };
                if lok && rok {
                    return strtr(message, params);
                }
            }
        } else if let Some(c) = regex_named_rule().captures(part) {
            standard.push(c[1].to_string());
        } else {
            standard.push(part.to_string());
        }
    }
    let pos = plural_position(number, locale);
    match standard.get(pos) {
        Some(m) => strtr(m, params),
        None if parts.len() == 1 && !standard.is_empty() => strtr(&standard[0], params),
        // Symfony throws InvalidArgumentException – keep the message unchanged
        None => strtr(msg, params),
    }
}

/// preg_match_all('/(?:\|\||[^\|])++/')
fn split_plural_parts(msg: &str) -> Vec<String> {
    let mut out = vec![];
    let mut cur = String::new();
    let b: Vec<char> = msg.chars().collect();
    let mut i = 0;
    while i < b.len() {
        if b[i] == '|' {
            if i + 1 < b.len() && b[i + 1] == '|' {
                cur.push_str("||");
                i += 2;
                continue;
            }
            if !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
            i += 1;
            continue;
        }
        cur.push(b[i]);
        i += 1;
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn regex_interval() -> &'static regex::Regex {
    static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    RE.get_or_init(|| {
        regex::Regex::new(
            r"(?s)^(?:\{\s*(?P<set>-?\d+(?:\.\d+)?(?:\s*,\s*-?\d+(?:\.\d+)?)*)\s*\}|(?P<ld>[\[\]])\s*(?P<left>-Inf|-?\d+(?:\.\d+)?)\s*,\s*(?P<right>\+?Inf|-?\d+(?:\.\d+)?)\s*(?P<rd>[\[\]]))\s*(?P<message>.*?)$",
        )
        .unwrap()
    })
}

fn regex_named_rule() -> &'static regex::Regex {
    static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    RE.get_or_init(|| regex::Regex::new(r"(?s)^\w+:\s*(.*?)$").unwrap())
}

/// PHP is_numeric() + (float) cast
fn php_numeric(s: &str) -> Option<f64> {
    let t = s.trim_start_matches([' ', '\t', '\n', '\r', '\x0b', '\x0c']).trim_end_matches([' ', '\t', '\n', '\r', '\x0b', '\x0c']);
    if t.is_empty() || t.contains(|c: char| c.is_ascii_alphabetic() && c != 'e' && c != 'E') {
        return None;
    }
    t.parse::<f64>().ok().filter(|n| n.is_finite())
}

/// strtr($str, $array) – longest keys first, no re-replacement.
pub fn strtr(s: &str, params: &[(String, String)]) -> String {
    if params.is_empty() {
        return s.to_string();
    }
    let mut keys: Vec<&(String, String)> = params.iter().filter(|(k, _)| !k.is_empty()).collect();
    keys.sort_by(|a, b| b.0.len().cmp(&a.0.len()));
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    'outer: while i < s.len() {
        for (k, v) in &keys {
            if s[i..].starts_with(k.as_str()) {
                out.push_str(v);
                i += k.len();
                continue 'outer;
            }
        }
        let c = s[i..].chars().next().unwrap();
        out.push(c);
        i += c.len_utf8();
    }
    out
}

/// TranslatorTrait::getPluralizationRule
pub fn plural_position(number: f64, locale: &str) -> usize {
    let n = number.abs();
    let lang = if locale != "pt_BR" && locale != "en_US_POSIX" && locale.len() > 3 {
        &locale[..locale.rfind('_').unwrap_or(locale.len())]
    } else {
        locale
    };
    let i = n as i64;
    let m10 = i % 10;
    let m100 = i % 100;
    match lang {
        "af" | "bn" | "bg" | "ca" | "da" | "de" | "el" | "en" | "en_US_POSIX" | "eo" | "es" | "et" | "eu" | "fa"
        | "fi" | "fo" | "fur" | "fy" | "gl" | "gu" | "ha" | "he" | "hu" | "is" | "it" | "ku" | "lb" | "ml" | "mn"
        | "mr" | "nah" | "nb" | "ne" | "nl" | "nn" | "no" | "oc" | "om" | "or" | "pa" | "pap" | "ps" | "pt" | "so"
        | "sq" | "sv" | "sw" | "ta" | "te" | "tk" | "ur" | "zu" => usize::from(n != 1.0),
        "am" | "bh" | "fil" | "fr" | "gun" | "hi" | "hy" | "ln" | "mg" | "nso" | "pt_BR" | "ti" | "wa" => {
            usize::from(n >= 2.0)
        }
        "be" | "bs" | "hr" | "ru" | "sh" | "sr" | "uk" => {
            if m10 == 1 && m100 != 11 {
                0
            } else if (2..=4).contains(&m10) && !(10..20).contains(&m100) {
                1
            } else {
                2
            }
        }
        "cs" | "sk" => {
            if n == 1.0 {
                0
            } else if (2.0..=4.0).contains(&n) {
                1
            } else {
                2
            }
        }
        "ga" => {
            if n == 1.0 {
                0
            } else if n == 2.0 {
                1
            } else {
                2
            }
        }
        "lt" => {
            if m10 == 1 && m100 != 11 {
                0
            } else if m10 >= 2 && !(10..20).contains(&m100) {
                1
            } else {
                2
            }
        }
        "sl" => match m100 {
            1 => 0,
            2 => 1,
            3 | 4 => 2,
            _ => 3,
        },
        "mk" => usize::from(m10 != 1),
        "mt" => {
            if n == 1.0 {
                0
            } else if n == 0.0 || (2..=10).contains(&m100) {
                1
            } else if (11..=19).contains(&m100) {
                2
            } else {
                3
            }
        }
        "lv" => {
            if n == 0.0 {
                0
            } else if m10 == 1 && m100 != 11 {
                1
            } else {
                2
            }
        }
        "pl" => {
            if n == 1.0 {
                0
            } else if (2..=4).contains(&m10) && !(12..=14).contains(&m100) {
                1
            } else {
                2
            }
        }
        "cy" => {
            if n == 1.0 {
                0
            } else if n == 2.0 {
                1
            } else if n == 8.0 || n == 11.0 {
                2
            } else {
                3
            }
        }
        "ro" => {
            if n == 1.0 {
                0
            } else if n == 0.0 || (1..20).contains(&m100) {
                1
            } else {
                2
            }
        }
        "ar" => {
            if n == 0.0 {
                0
            } else if n == 1.0 {
                1
            } else if n == 2.0 {
                2
            } else if (3..=10).contains(&m100) {
                3
            } else if (11..=99).contains(&m100) {
                4
            } else {
                5
            }
        }
        _ => 0,
    }
}

/// `i18n.default_locale` from the project's `_config/*.yml` (the only i18n setting a project
/// without Fluent usually changes); `en_US` otherwise.
pub fn default_locale(base_path: &Path) -> String {
    let mut found = None;
    let mut files: Vec<PathBuf> = std::fs::read_dir(base_path.join("app/_config"))
        .map(|d| d.flatten().map(|e| e.path()).collect())
        .unwrap_or_default();
    files.sort();
    for f in files {
        if f.extension().and_then(|e| e.to_str()) != Some("yml") {
            continue;
        }
        let Ok(src) = std::fs::read_to_string(&f) else { continue };
        let Ok(docs) = yaml_rust2::YamlLoader::load_from_str(&src) else { continue };
        for d in docs {
            let Some(h) = d.as_hash() else { continue };
            for (k, v) in h {
                let Some(k) = k.as_str() else { continue };
                if k.trim_start_matches('\\') == "SilverStripe\\i18n\\i18n" {
                    if let Some(l) = v["default_locale"].as_str() {
                        found = Some(l.to_string());
                    }
                }
            }
        }
    }
    found.unwrap_or_else(|| "en_US".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plurals() {
        let t = Translator::default();
        let one = t.t("X.Y", "{count} sec|{count} secs", &[("count", "1".into())]);
        assert_eq!(one, "1 sec");
        assert_eq!(t.t("X.Y", "{count} sec|{count} secs", &[("count", "5".into())]), "5 secs");
        assert_eq!(plural_position(3.0, "cs_CZ"), 1);
        assert_eq!(plural_position(5.0, "sk"), 2);
        assert_eq!(plural_position(22.0, "ru"), 1);
        assert_eq!(strtr("{a}{ab}", &[("{a}".into(), "1".into()), ("{ab}".into(), "{a}".into())]), "1{a}");
    }
}

/// ModuleManifest order (`module_priority`: project, other modules by name, then cms, admin, assets,
/// framework) – a module is a vendor package with `_config/` or `_config.php`.
pub fn sorted_modules(base: &Path) -> Vec<PathBuf> {
    const TAIL: &[&str] = &["silverstripe/cms", "silverstripe/admin", "silverstripe/assets", "silverstripe/framework"];
    let mut others: Vec<(String, PathBuf)> = vec![];
    let mut vendors: Vec<PathBuf> = std::fs::read_dir(base.join("vendor")).map(|r| r.flatten().map(|e| e.path()).collect()).unwrap_or_default();
    vendors.sort();
    for v in vendors {
        let Ok(pkgs) = std::fs::read_dir(&v) else { continue };
        for p in pkgs.flatten().map(|e| e.path()) {
            if !(p.join("_config").is_dir() || p.join("_config.php").is_file()) {
                continue;
            }
            let name = format!("{}/{}", v.file_name().unwrap_or_default().to_string_lossy(), p.file_name().unwrap_or_default().to_string_lossy());
            others.push((name, p));
        }
    }
    others.sort_by(|a, b| a.0.cmp(&b.0));
    let mut out = vec![base.join("app")];
    out.extend(others.iter().filter(|(n, _)| !TAIL.contains(&n.as_str())).map(|(_, p)| p.clone()));
    out.extend(TAIL.iter().filter_map(|t| others.iter().find(|(n, _)| n == t)).map(|(_, p)| p.clone()));
    out
}

/// Sources::getLangDirs(): module dirs in manifest order, then theme dirs; the first one wins.
pub fn lang_dirs(base: &Path, themes: &[&str]) -> Vec<PathBuf> {
    let mut out = sorted_modules(base);
    out.extend(themes.iter().map(|t| base.join(t)));
    out.retain(|d| d.join("lang").is_dir());
    out
}

#[cfg(test)]
mod lang_dir_tests {
    /// Same order as `(new Sources)->getLangDirs()` in ss-php
    #[test]
    fn lang_dirs_match_php() {
        let base = crate::default_base_path();
        let got: Vec<String> = super::lang_dirs(&base, &["themes/startup-theme"])
            .iter()
            .map(|d| d.strip_prefix(&base).unwrap().to_string_lossy().into_owned())
            .collect();
        let php = "asset-admin errorpage htmleditor-tinymce login-forms mimevalidator reports session-manager siteconfig versioned versioned-admin cms admin assets framework";
        let mut want: Vec<String> = php.split(' ').map(|m| format!("vendor/silverstripe/{m}")).collect();
        if base.join("themes/startup-theme/lang").is_dir() {
            want.push("themes/startup-theme".into());
        }
        assert_eq!(got, want);
    }
}
