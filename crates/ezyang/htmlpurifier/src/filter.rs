//! `HTMLPurifier_Filter`: represents a pre or post processing filter on HTML Purifier's output
//!
//! Sometimes, a little ad-hoc fixing of HTML has to be done before it gets sent through HTML Purifier:
//! you can use filters to acheive this effect. For instance, YouTube videos can be preserved using this
//! manner. You could have used a decorator for this task, but PHP's support for them is not terribly
//! robust, so we're going to just loop through the filters.
//!
//! Filters should be exited first in, last out. If there are three filters, named 1, 2 and 3, the order
//! of execution should go 1->preFilter, 2->preFilter, 3->preFilter, purify, 3->postFilter,
//! 2->postFilter, 1->postFilter.
//!
//! Note: Methods are not declared abstract as it is perfectly legitimate for an implementation not to
//! want anything to happen on a step
//!
//! `Filter_ExtractStyleBlocks` is not ported: it needs the third-party csstidy library, without which
//! PHP fails as well (the class `csstidy` is not found).

pub mod you_tube;

use std::rc::Rc;

use crate::config::Config;
use crate::context::Context;

/// A shared filter
pub type FilterRef = Rc<dyn Filter>;

/// `HTMLPurifier_Filter`
pub trait Filter {
    /// Name of the filter for identification purposes.
    fn name(&self) -> &str;
    /// Pre-processor function, handles HTML before HTML Purifier
    fn pre_filter(&self, html: String, _config: &Config, _context: &Context) -> String {
        html
    }
    /// Post-processor function, handles HTML after HTML Purifier
    fn post_filter(&self, html: String, _config: &Config, _context: &Context) -> String {
        html
    }
}

/// `new HTMLPurifier_Filter_$name` for the filters of the library
pub fn create(name: &str) -> FilterRef {
    match name {
        "YouTube" => Rc::new(you_tube::YouTube),
        "ExtractStyleBlocks" => crate::php::throw("Error", "Class \"csstidy\" not found"),
        _ => crate::php::throw("Error", format!("Class \"HTMLPurifier_Filter_{name}\" not found")),
    }
}
