//! `HTMLPurifier_URIFilter`: chainable filters for custom URI processing.
//!
//! These filters can perform custom actions on a URI filter object, including transformation or
//! blacklisting. A filter named Foo must have a corresponding configuration directive %URI.Foo, unless
//! always_load is specified to be true.
//!
//! The following contexts may be available while URIFilters are being processed:
//!
//!  - EmbeddedURI: true if URI is an embedded resource that will be loaded automatically on page load
//!  - CurrentToken: a reference to the token that is currently being processed
//!  - CurrentAttr: the name of the attribute that is currently being processed
//!  - CurrentCSSProperty: the name of the CSS property that is currently being processed (if applicable)
//!
//! Warning: this filter is called before scheme object validation occurs. Make sure, if you require a
//! specific scheme object, you you check that it exists. This allows filters to convert proprietary URI
//! schemes into regular ones.

pub mod disable_external;
pub mod disable_external_resources;
pub mod disable_resources;
pub mod host_blacklist;
pub mod make_absolute;
pub mod munge;
pub mod safe_iframe;

use std::cell::RefCell;
use std::rc::Rc;

use crate::config::Config;
use crate::context::Context;
use crate::uri::URI;

/// A shared filter (filters are prepared once and then used by the definition)
pub type URIFilterRef = Rc<RefCell<dyn URIFilter>>;

/// `HTMLPurifier_URIFilter` (abstract)
pub trait URIFilter {
    /// Unique identifier of filter.
    fn name(&self) -> &str;
    /// True if this filter should be run after scheme validation.
    fn post(&self) -> bool {
        false
    }
    /// True if this filter should always be loaded. This permits a filter to be named Foo without the
    /// corresponding %URI.Foo directive existing.
    fn always_load(&self) -> bool {
        false
    }
    /// Performs initialization for the filter. If the filter returns false, this means that it shouldn't be
    /// considered active.
    fn prepare(&mut self, _config: &Config) -> bool {
        true
    }
    /// Filter a URI object. The URI may be replaced (`$uri` is a reference in PHP).
    fn filter(&mut self, uri: &mut URI, config: &Config, context: &Context) -> bool;
}
