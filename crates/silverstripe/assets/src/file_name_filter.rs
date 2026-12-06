//! `SilverStripe\Assets\FileNameFilter` and FolderNameFilter – clean a file or folder name for the
//! asset store: transliterate, replace whitespace, drop other characters, collapse `__` and `--`.

use framework::core::config::config::Config;
use framework::php_regex::preg_replace;
use framework::view::parsers::transliterator::Transliterator;

/// FileNameFilter / FolderNameFilter
fn class(folder: bool) -> &'static str {
    if folder {
        "SilverStripe\\Assets\\FolderNameFilter"
    } else {
        "SilverStripe\\Assets\\FileNameFilter"
    }
}

/// getReplacements(): `default_replacements` (FolderNameFilter's own, then FileNameFilter's)
pub fn get_replacements(folder: bool) -> Vec<(String, String)> {
    Config::for_class(class(folder)).get_string_map("default_replacements")
}

/// getTransliterator(): one when `default_use_transliterator`
pub fn get_transliterator(folder: bool) -> Option<Transliterator> {
    Config::for_class(class(folder)).get_bool("default_use_transliterator").then_some(Transliterator)
}

/// pathinfo(): (filename without extension, extension) of the basename
pub fn pathinfo(name: &str) -> (&str, Option<&str>) {
    let base = name.rsplit('/').next().unwrap_or("");
    match base.rfind('.') {
        Some(i) => (&base[..i], Some(&base[i + 1..])),
        None => (base, None),
    }
}

/// PHP uniqid()
fn uniqid() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    format!("{:8x}{:05x}", now.as_secs(), now.subsec_micros())
}

/// FileNameFilter::filter() (`folder`: FolderNameFilter)
pub fn filter(name: &str, folder: bool) -> String {
    let ext = pathinfo(name).1.unwrap_or("").to_string();
    let mut name = name.to_string();
    if let Some(transliterator) = get_transliterator(folder) {
        name = transliterator.to_ascii(&name);
    }
    for (regex, replace) in get_replacements(folder) {
        name = preg_replace(&regex, &replace, &name);
    }
    if name == ext || pathinfo(&name).0.is_empty() {
        name = uniqid();
        if !ext.is_empty() {
            name.push('.');
            name.push_str(&ext);
        }
    }
    name
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_like_php() {
        assert_eq!(filter("a..b", false), "a..b");
        assert_eq!(filter("a..b", true), "a--b");
        assert_eq!(filter("Ünïcödé fíle ñame.JPG", false), "Uenicoede-file-name.JPG");
        assert_eq!(filter("Ünïcödé fíle ñame.JPG", true), "Uenicoede-file-name-JPG");
        assert_eq!(filter("__x__y.png", false), "x_y.png");
        assert_eq!(filter("x.", true), "x-");
        assert!(filter(".htaccess", false).ends_with(".htaccess"));
        assert_eq!(filter(".htaccess", false).len(), 13 + 9);
    }
}

#[cfg(test)]
mod filter_dump {
    use framework::view::parsers::filter_interface::FilterInterface;
    use framework::view::parsers::url_segment_filter::URLSegmentFilter;

    /// SS_FILTER_CASES (one name per line, `\t` = tab) → SS_FILTER_DUMP: JSON lines of
    /// [name, URLSegmentFilter, URLSegmentFilter with multibyte, FileNameFilter, FolderNameFilter];
    /// compared with PHP by tools/config-compare.sh
    #[test]
    #[ignore]
    fn dump_filters() {
        let (Ok(cases), Ok(dump)) = (std::env::var("SS_FILTER_CASES"), std::env::var("SS_FILTER_DUMP")) else { return };
        let uniq = |input: &str, out: String| {
            let hex = |s: &str| s.is_char_boundary(13.min(s.len())) && s.len() >= 13 && s[..13].chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase());
            if hex(&out) && !hex(input) { format!("UNIQ{}", &out[13..]) } else { out }
        };
        let mut lines = vec![];
        for case in std::fs::read_to_string(cases).unwrap().lines() {
            let c = case.replace("\\t", "\t");
            let mut multibyte = URLSegmentFilter::default();
            multibyte.set_allow_multibyte(true);
            let row = vec![
                c.clone(),
                URLSegmentFilter::default().filter(&c),
                multibyte.filter(&c),
                uniq(&c, super::filter(&c, false)),
                uniq(&c, super::filter(&c, true)),
            ];
            lines.push(serde_json::to_string(&row).unwrap());
        }
        std::fs::write(dump, lines.join("\n") + "\n").unwrap();
    }
}
