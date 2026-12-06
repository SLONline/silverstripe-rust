//! `HTMLPurifier_URIFilter_DisableExternal`

use crate::config::Config;
use crate::context::Context;
use crate::uri::URI;
use crate::uri_filter::URIFilter;

/// `HTMLPurifier_URIFilter_DisableExternal`
#[derive(Clone, Default)]
pub struct DisableExternal {
    /// the parts of the host the configuration names, reversed (None: PHP's false)
    pub(crate) our_host_parts: Option<Vec<String>>,
}

impl DisableExternal {
    /// `new HTMLPurifier_URIFilter_DisableExternal()`
    pub fn new() -> Self {
        DisableExternal::default()
    }
    pub(crate) fn do_prepare(&mut self, config: &Config) {
        if let Some(our_host) = &config.get_uri_definition().host {
            self.our_host_parts = Some(our_host.split('.').rev().map(String::from).collect());
        }
    }
    pub(crate) fn do_filter(&self, uri: &URI) -> bool {
        let host = match &uri.host {
            None => return true,
            Some(h) => h,
        };
        let ours = match &self.our_host_parts {
            None => return false,
            Some(o) => o,
        };
        let host_parts: Vec<&str> = host.split('.').rev().collect();
        for (i, x) in ours.iter().enumerate() {
            match host_parts.get(i) {
                None => return false,
                Some(p) if !crate::php::loose_eq_str(p, x) => return false,
                _ => {}
            }
        }
        true
    }
}

impl URIFilter for DisableExternal {
    fn name(&self) -> &str {
        "DisableExternal"
    }
    fn prepare(&mut self, config: &Config) -> bool {
        self.do_prepare(config);
        true
    }
    fn filter(&mut self, uri: &mut URI, _config: &Config, _context: &Context) -> bool {
        self.do_filter(uri)
    }
}
