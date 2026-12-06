//! SilverStripe\View\Parsers\URLSegmentFilter – page titles and file names to URL segments.


use crate::core::config::config::Config;
use crate::php_regex::preg_replace;

use super::filter_interface::FilterInterface;
use super::transliterator::Transliterator;

const CLASS: &str = "SilverStripe\\View\\Parsers\\URLSegmentFilter";

/// The default replacement that removes non-ASCII characters (dropped when multibyte is allowed)
const NON_ASCII: &str = r"/[^A-Za-z0-9\-]+/u";

/// `URLSegmentFilter`: turns titles and file names into URL segments.
pub struct URLSegmentFilter {
    /// replacements: PCRE pattern => replacement (empty = default_replacements)
    pub replacements: Vec<(String, String)>,
    /// setTransliterator(); None = URLSegmentFilter.default_use_transliterator
    transliterator: Option<Option<Transliterator>>,
    /// setAllowMultibyte(); None = URLSegmentFilter.default_allow_multibyte (false)
    allow_multibyte: Option<bool>,
}

impl Default for URLSegmentFilter {
    fn default() -> Self {
        URLSegmentFilter { replacements: vec![], transliterator: None, allow_multibyte: None }
    }
}

impl URLSegmentFilter {
    /// `setReplacements()`
    pub fn set_replacements(&mut self, replacements: Vec<(String, String)>) -> &mut Self {
        self.replacements = replacements;
        self
    }

    /// `setTransliterator()` (None disables transliteration)
    pub fn set_transliterator(&mut self, t: Option<Transliterator>) -> &mut Self {
        self.transliterator = Some(t);
        self
    }

    /// getTransliterator(): the set one, else one when `default_use_transliterator`
    pub fn get_transliterator(&self) -> Option<Transliterator> {
        match &self.transliterator {
            Some(t) => t.clone(),
            None => Config::for_class(CLASS).get_bool("default_use_transliterator").then_some(Transliterator),
        }
    }

    /// `setAllowMultibyte()`
    pub fn set_allow_multibyte(&mut self, b: bool) {
        self.allow_multibyte = Some(b);
    }

    /// `getAllowMultibyte()`: the set value, else `default_allow_multibyte`.
    pub fn get_allow_multibyte(&self) -> bool {
        self.allow_multibyte.unwrap_or_else(|| Config::for_class(CLASS).get_bool("default_allow_multibyte"))
    }

    /// getReplacements(): the set ones, else `default_replacements`
    pub fn get_replacements(&self) -> Vec<(String, String)> {
        if !self.replacements.is_empty() {
            return self.replacements.clone();
        }
        Config::for_class(CLASS).get_string_map("default_replacements")
    }
}

impl FilterInterface for URLSegmentFilter {
    /// filter()
    fn filter(&self, name: &str) -> String {
        let mut name = name.to_string();
        if !self.get_allow_multibyte() {
            // Only transliterate when no multibyte support is requested
            if let Some(t) = self.get_transliterator() {
                name = t.to_ascii(&name);
            }
        }
        name = name.to_lowercase();
        let mut replacements = self.get_replacements();
        // Unset automated removal of non-ASCII characters, and don't try to transliterate
        if self.get_allow_multibyte() {
            replacements.retain(|(regex, _)| regex != NON_ASCII);
        }
        for (regex, replace) in &replacements {
            name = preg_replace(regex, replace, &name);
        }
        if self.get_allow_multibyte() {
            name = crate::view::dbfield::urlencode(&name, true);
        }
        name
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Output of PHP URLSegmentFilter (testdata/gen_url_segment.php), default and multibyte.
    #[test]
    fn matches_php() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/src/view/testdata/");
        let cases = std::fs::read_to_string(format!("{dir}url_segment_cases.txt")).unwrap();
        let expected = std::fs::read_to_string(format!("{dir}url_segment_expected.txt")).unwrap();
        let f = URLSegmentFilter::default();
        let mut m = URLSegmentFilter::default();
        m.set_allow_multibyte(true);
        let mut fails = vec![];
        for (case, exp) in cases.lines().zip(expected.lines()) {
            let got = format!("{}\t{}", f.filter(case), m.filter(case));
            if got != exp {
                fails.push(format!("{case:?}\n  PHP: {exp}\n  RS : {got}"));
            }
        }
        assert_eq!(cases.lines().count(), expected.lines().count());
        assert!(fails.is_empty(), "{}", fails.join("\n"));
    }
}
