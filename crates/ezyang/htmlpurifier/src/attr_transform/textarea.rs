//! `HTMLPurifier_AttrTransform_Textarea`: sets height/width defaults for <textarea>

use crate::attr_transform::{isset, AttrTransform};
use crate::config::Config;
use crate::context::Context;
use crate::php::PArray;

/// `HTMLPurifier_AttrTransform_Textarea`
#[derive(Clone, Default)]
pub struct Textarea;

impl AttrTransform for Textarea {
    fn transform(&self, mut attr: PArray<String>, _config: &Config, _context: &Context) -> PArray<String> {
        // Calculated from Firefox
        if !isset(&attr, "cols") {
            attr.set("cols", "22".to_string());
        }
        if !isset(&attr, "rows") {
            attr.set("rows", "3".to_string());
        }
        attr
    }
}
