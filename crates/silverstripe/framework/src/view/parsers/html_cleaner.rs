//! `SilverStripe\View\Parsers\HTMLCleaner` and its subclasses `TidyHTMLCleaner` / `PurifierHTMLCleaner`.
//!
//! The reference install has neither HTMLPurifier nor the tidy extension, so `HTMLCleaner::inst()` returns null
//! there and HtmlDiff::cleanHTML() leaves the HTML as it is (see html_diff.rs). The cleaners keep their config
//! handling; cleanHTML() fails as in PHP without those libraries (`Error: Class "tidy" not found`,
//! `Error: Class "HTMLPurifier" not found`).

use crate::php_serialize::PhpValue;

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
/// neither is available, so null
pub fn inst() -> Option<Box<dyn HTMLCleaner>> {
    None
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

/// PurifierHTMLCleaner (needs ezyang/htmlpurifier)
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
    /// cleanHTML(): `new HTMLPurifier()` – the reference install has no ezyang/htmlpurifier
    fn clean_html(&self, _content: &str) -> Result<String, String> {
        Err("Error: Class \"HTMLPurifier\" not found".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_libraries() {
        assert!(inst().is_none());
        let tidy = TidyHTMLCleaner::new(Some(vec![("wrap".into(), PhpValue::Int(80))]));
        assert_eq!(tidy.config().iter().find(|(k, _)| k == "wrap").map(|(_, v)| v.clone()), Some(PhpValue::Int(80)));
        assert_eq!(tidy.clean_html("<p>x"), Err("Error: Class \"tidy\" not found".into()));
        assert_eq!(PurifierHTMLCleaner::new(None).clean_html("<p>x"), Err("Error: Class \"HTMLPurifier\" not found".into()));
    }
}
