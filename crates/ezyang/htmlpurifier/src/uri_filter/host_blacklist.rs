//! `HTMLPurifier_URIFilter_HostBlacklist`

use crate::config::Config;
use crate::context::Context;
use crate::php::Value;
use crate::uri::URI;
use crate::uri_filter::URIFilter;

/// `HTMLPurifier_URIFilter_HostBlacklist`
#[derive(Clone, Default)]
pub struct HostBlacklist {
    blacklist: Vec<String>,
}

impl HostBlacklist {
    /// `new HTMLPurifier_URIFilter_HostBlacklist()`
    pub fn new() -> Self {
        HostBlacklist::default()
    }
}

impl URIFilter for HostBlacklist {
    fn name(&self) -> &str {
        "HostBlacklist"
    }
    fn prepare(&mut self, config: &Config) -> bool {
        self.blacklist = match config.get("URI.HostBlacklist") {
            Value::Arr(a) => a.values().map(|v| v.to_php_string()).collect(),
            _ => Vec::new(),
        };
        true
    }
    fn filter(&mut self, uri: &mut URI, _config: &Config, _context: &Context) -> bool {
        for fragment in &self.blacklist {
            if let Some(h) = &uri.host {
                if h.contains(fragment.as_str()) {
                    return false;
                }
            }
        }
        true
    }
}
