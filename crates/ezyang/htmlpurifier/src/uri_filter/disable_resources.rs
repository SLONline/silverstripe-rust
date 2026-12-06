//! `HTMLPurifier_URIFilter_DisableResources`

use crate::config::Config;
use crate::context::Context;
use crate::uri::URI;
use crate::uri_filter::URIFilter;

/// `HTMLPurifier_URIFilter_DisableResources`
#[derive(Clone, Default)]
pub struct DisableResources;

impl DisableResources {
    /// `new HTMLPurifier_URIFilter_DisableResources()`
    pub fn new() -> Self {
        DisableResources
    }
}

impl URIFilter for DisableResources {
    fn name(&self) -> &str {
        "DisableResources"
    }
    fn filter(&mut self, _uri: &mut URI, _config: &Config, context: &Context) -> bool {
        !context.embedded_uri.try_get().unwrap_or(false)
    }
}
