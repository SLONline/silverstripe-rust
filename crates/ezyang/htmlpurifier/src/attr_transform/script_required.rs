//! `HTMLPurifier_AttrTransform_ScriptRequired`: implements required attribute stipulation for <script>

use crate::attr_transform::{isset, AttrTransform};
use crate::config::Config;
use crate::context::Context;
use crate::php::PArray;

/// `HTMLPurifier_AttrTransform_ScriptRequired`
#[derive(Clone, Default)]
pub struct ScriptRequired;

impl AttrTransform for ScriptRequired {
    fn transform(&self, mut attr: PArray<String>, _config: &Config, _context: &Context) -> PArray<String> {
        if !isset(&attr, "type") {
            attr.set("type", "text/javascript".to_string());
        }
        attr
    }
}
