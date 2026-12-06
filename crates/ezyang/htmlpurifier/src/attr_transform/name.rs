//! `HTMLPurifier_AttrTransform_Name`: pre-transform that changes deprecated name attribute to ID if
//! necessary

use crate::attr_transform::{confiscate_attr, isset, AttrTransform};
use crate::config::Config;
use crate::context::Context;
use crate::php::PArray;

/// `HTMLPurifier_AttrTransform_Name`
#[derive(Clone, Default)]
pub struct Name;

impl AttrTransform for Name {
    fn transform(&self, mut attr: PArray<String>, config: &Config, _context: &Context) -> PArray<String> {
        // Abort early if we're using relaxed definition of name
        if config.get_bool("HTML.Attr.Name.UseCDATA") {
            return attr;
        }
        if !isset(&attr, "name") {
            return attr;
        }
        let id = confiscate_attr(&mut attr, "name").unwrap_or_default();
        if isset(&attr, "id") {
            return attr;
        }
        attr.set("id", id);
        attr
    }
}
