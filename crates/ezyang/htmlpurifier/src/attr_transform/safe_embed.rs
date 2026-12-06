//! `HTMLPurifier_AttrTransform_SafeEmbed`

use crate::attr_transform::AttrTransform;
use crate::config::Config;
use crate::context::Context;
use crate::php::PArray;

/// `HTMLPurifier_AttrTransform_SafeEmbed`
#[derive(Clone, Default)]
pub struct SafeEmbed;

impl SafeEmbed {
    /// `$name`
    pub const NAME: &'static str = "SafeEmbed";
}

impl AttrTransform for SafeEmbed {
    fn transform(&self, mut attr: PArray<String>, _config: &Config, _context: &Context) -> PArray<String> {
        attr.set("allowscriptaccess", "never".to_string());
        attr.set("allownetworking", "internal".to_string());
        attr.set("type", "application/x-shockwave-flash".to_string());
        attr
    }
}
