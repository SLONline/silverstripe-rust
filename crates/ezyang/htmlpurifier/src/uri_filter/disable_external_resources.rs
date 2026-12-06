//! `HTMLPurifier_URIFilter_DisableExternalResources`

use crate::config::Config;
use crate::context::Context;
use crate::uri::URI;
use crate::uri_filter::disable_external::DisableExternal;
use crate::uri_filter::URIFilter;

/// `HTMLPurifier_URIFilter_DisableExternalResources` (extends DisableExternal)
#[derive(Clone, Default)]
pub struct DisableExternalResources {
    parent: DisableExternal,
}

impl DisableExternalResources {
    /// `new HTMLPurifier_URIFilter_DisableExternalResources()`
    pub fn new() -> Self {
        DisableExternalResources::default()
    }
}

impl URIFilter for DisableExternalResources {
    fn name(&self) -> &str {
        "DisableExternalResources"
    }
    fn prepare(&mut self, config: &Config) -> bool {
        self.parent.do_prepare(config);
        true
    }
    fn filter(&mut self, uri: &mut URI, _config: &Config, context: &Context) -> bool {
        if !context.embedded_uri.try_get().unwrap_or(false) {
            return true;
        }
        self.parent.do_filter(uri)
    }
}
