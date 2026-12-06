//! `HTMLPurifier_URIFilter_SafeIframe`: implements safety checks for safe iframes.
//!
//! Do not use this filter without %HTML.SafeIframe enabled: it is always loaded.

use crate::config::Config;
use crate::context::Context;
use crate::php;
use crate::uri::URI;
use crate::uri_filter::URIFilter;

/// `HTMLPurifier_URIFilter_SafeIframe`
#[derive(Clone, Default)]
pub struct SafeIframe {
    regexp: Option<String>,
}

impl SafeIframe {
    /// `new HTMLPurifier_URIFilter_SafeIframe()`
    pub fn new() -> Self {
        SafeIframe::default()
    }
}

impl URIFilter for SafeIframe {
    fn name(&self) -> &str {
        "SafeIframe"
    }
    fn always_load(&self) -> bool {
        true
    }
    fn prepare(&mut self, config: &Config) -> bool {
        self.regexp = config.get_opt_str("URI.SafeIframeRegexp");
        true
    }
    fn filter(&mut self, uri: &mut URI, config: &Config, context: &Context) -> bool {
        // check if filter not applicable
        if !config.get_bool("HTML.SafeIframe") {
            return true;
        }
        // check if the filter should actually trigger
        if !context.embedded_uri.try_get().unwrap_or(false) {
            return true;
        }
        let token = context.current_token.try_get().flatten();
        if !token.map(|t| t.borrow().name == "iframe").unwrap_or(false) {
            return true;
        }
        // check if we actually have some allowlists enabled
        if let Some(r) = &self.regexp {
            return php::preg_match(r, &uri.to_string());
        }
        let safe_hosts = config.get("URI.SafeIframeHosts");
        if safe_hosts.is_null() {
            return false;
        }
        match &uri.host {
            Some(h) => safe_hosts.lookup().isset(h),
            None => safe_hosts.lookup().isset(""),
        }
    }
}
