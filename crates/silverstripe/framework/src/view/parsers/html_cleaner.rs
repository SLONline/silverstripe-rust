//! `SilverStripe\View\Parsers\HTMLCleaner` and its subclasses `TidyHTMLCleaner` / `PurifierHTMLCleaner`.
//!
//! The reference install requires ezyang/htmlpurifier 4.19.1 (ported as crate ezyang-htmlpurifier) and has no tidy
//! extension, so `HTMLCleaner::inst()` returns a PurifierHTMLCleaner and HtmlDiff::cleanHTML() purifies the HTML
//! (see html_diff.rs). TidyHTMLCleaner::cleanHTML() fails as in PHP without tidy (`Error: Class "tidy" not found`).

use crate::php_serialize::PhpValue;
use crate::view::parsers::html_value::HtmlValue;
use htmlpurifier::{ConfigInput, HTMLPurifier};

/// `HTMLCleaner` (abstract PHP class): cleans HTML with a library.
pub trait HTMLCleaner {
    /// $config (defaultConfig merged with the constructor's)
    fn config(&self) -> &[(String, PhpValue)];
    /// setConfig()
    fn set_config(&mut self, config: Vec<(String, PhpValue)>);
    /// cleanHTML($content); Err is the Error PHP throws where the library is missing
    fn clean_html(&self, content: &str) -> Result<String, String>;
}

/// HTMLCleaner::__construct(): `array_merge($this->defaultConfig, $config)` when a config is given
pub fn merge_config(default: &[(&str, PhpValue)], config: Option<Vec<(String, PhpValue)>>) -> Vec<(String, PhpValue)> {
    let mut out: Vec<(String, PhpValue)> = default.iter().map(|(k, v)| (k.to_string(), v.clone())).collect();
    for (k, v) in config.unwrap_or_default() {
        match out.iter_mut().find(|(e, _)| *e == k) {
            Some(e) => e.1 = v,
            None => out.push((k, v)),
        }
    }
    out
}

/// HTMLCleaner::inst(): PurifierHTMLCleaner if HTMLPurifier exists, else TidyHTMLCleaner if tidy does, else null –
/// HTMLPurifier is always there (crate ezyang-htmlpurifier)
pub fn inst() -> Option<Box<dyn HTMLCleaner>> {
    Some(Box::new(PurifierHTMLCleaner::new(None)))
}

/// TidyHTMLCleaner (needs the tidy extension)
pub struct TidyHTMLCleaner {
    /// the tidy options (defaults merged with the constructor's)
    pub config: Vec<(String, PhpValue)>,
}

impl TidyHTMLCleaner {
    /// `new TidyHTMLCleaner($config)`: the tidy defaults (clean, XHTML output, body only, UTF-8) merged with `config`.
    pub fn new(config: Option<Vec<(String, PhpValue)>>) -> Self {
        let default = [
            ("clean", PhpValue::Bool(true)),
            ("output-xhtml", PhpValue::Bool(true)),
            ("show-body-only", PhpValue::Bool(true)),
            ("wrap", PhpValue::Int(0)),
            ("doctype", PhpValue::str("omit")),
            ("input-encoding", PhpValue::str("utf8")),
            ("output-encoding", PhpValue::str("utf8")),
        ];
        TidyHTMLCleaner { config: merge_config(&default, config) }
    }
}

impl HTMLCleaner for TidyHTMLCleaner {
    fn config(&self) -> &[(String, PhpValue)] {
        &self.config
    }
    fn set_config(&mut self, config: Vec<(String, PhpValue)>) {
        self.config = config;
    }
    /// cleanHTML(): `new tidy()` – the reference PHP has no tidy extension
    fn clean_html(&self, _content: &str) -> Result<String, String> {
        Err("Error: Class \"tidy\" not found".into())
    }
}

/// PurifierHTMLCleaner (ezyang/htmlpurifier)
pub struct PurifierHTMLCleaner {
    /// the HTMLPurifier options
    pub config: Vec<(String, PhpValue)>,
}

impl PurifierHTMLCleaner {
    /// `new PurifierHTMLCleaner($config)`
    pub fn new(config: Option<Vec<(String, PhpValue)>>) -> Self {
        PurifierHTMLCleaner { config: merge_config(&[], config) }
    }
}

impl HTMLCleaner for PurifierHTMLCleaner {
    fn config(&self) -> &[(String, PhpValue)] {
        &self.config
    }
    fn set_config(&mut self, config: Vec<(String, PhpValue)>) {
        self.config = config;
    }
    /// cleanHTML(): purify with the default HTMLPurifier configuration, then normalise through HTMLValue
    fn clean_html(&self, content: &str) -> Result<String, String> {
        let mut html = HTMLPurifier::new(ConfigInput::Default);
        let doc = HtmlValue::new(&html.purify(content, None));
        Ok(doc.get_content())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inst_and_tidy() {
        assert_eq!(inst().map(|c| c.clean_html("<p>x<script>y</script>")), Some(Ok("<p>x</p>".into())));
        let tidy = TidyHTMLCleaner::new(Some(vec![("wrap".into(), PhpValue::Int(80))]));
        assert_eq!(tidy.config().iter().find(|(k, _)| k == "wrap").map(|(_, v)| v.clone()), Some(PhpValue::Int(80)));
        assert_eq!(tidy.clean_html("<p>x"), Err("Error: Class \"tidy\" not found".into()));
    }

    #[test]
    fn purifier_cleaner() {
        let cleaner = PurifierHTMLCleaner::new(None);
        assert_eq!(cleaner.clean_html("<p>x<script>alert(1)</script>"), Ok("<p>x</p>".into()));
        // expected values from PHP with ezyang/htmlpurifier 4.19.1 installed
        assert_eq!(cleaner.clean_html("<b>a<i>b</b>c"), Ok("<b>a<i>b</i></b>c".into()));
        assert_eq!(
            cleaner.clean_html("a & b <3 <img src=\"x.png\">"),
            Ok("a &amp; b &lt;3 <img src=\"x.png\" alt=\"x.png\">".into())
        );
        assert_eq!(cleaner.clean_html("<p>\u{e9}&nbsp;x</p>"), Ok("<p>\u{e9}&nbsp;x</p>".into()));
    }
}
