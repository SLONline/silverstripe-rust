//! `HTMLPurifier_AttrTransform_Lang`: post-transform that copies lang's value to xml:lang (and vice-versa)
//!
//! Theoretically speaking, this could be a pre-transform, but putting post is more efficient.

use crate::attr_transform::{isset, AttrTransform};
use crate::config::Config;
use crate::context::Context;
use crate::php::PArray;

/// `HTMLPurifier_AttrTransform_Lang`
#[derive(Clone, Default)]
pub struct Lang;

impl AttrTransform for Lang {
    fn transform(&self, mut attr: PArray<String>, _config: &Config, _context: &Context) -> PArray<String> {
        let lang = if isset(&attr, "lang") { attr.get_s("lang").cloned() } else { None };
        let xml_lang = if isset(&attr, "xml:lang") { attr.get_s("xml:lang").cloned() } else { None };
        if lang.is_some() && xml_lang.is_none() {
            attr.set("xml:lang", lang.unwrap());
        } else if let Some(x) = xml_lang {
            attr.set("lang", x);
        }
        attr
    }
}
