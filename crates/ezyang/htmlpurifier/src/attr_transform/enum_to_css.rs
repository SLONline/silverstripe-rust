//! `HTMLPurifier_AttrTransform_EnumToCSS`: generic pre-transform that converts an attribute with a fixed
//! number of values (enumerated) to CSS.

use crate::attr_transform::{isset, prepend_css, value_str, AttrTransform};
use crate::config::Config;
use crate::context::Context;
use crate::php::{self, Key, PArray};

/// `HTMLPurifier_AttrTransform_EnumToCSS`
#[derive(Clone)]
pub struct EnumToCSS {
    /// Name of attribute to transform from.
    attr: String,
    /// Lookup array of attribute values to CSS.
    enum_to_css: PArray<String>,
    /// Case sensitivity of the matching.
    case_sensitive: bool,
}

impl EnumToCSS {
    /// `new HTMLPurifier_AttrTransform_EnumToCSS($attr, $enum_to_css, $case_sensitive)`
    pub fn new(attr: &str, enum_to_css: &[(&str, &str)], case_sensitive: bool) -> Self {
        EnumToCSS {
            attr: attr.to_string(),
            enum_to_css: PArray::from_pairs(enum_to_css.iter().map(|(k, v)| (*k, v.to_string()))),
            case_sensitive,
        }
    }
}

impl AttrTransform for EnumToCSS {
    fn transform(&self, mut attr: PArray<String>, _config: &Config, _context: &Context) -> PArray<String> {
        if !isset(&attr, &self.attr) {
            return attr;
        }
        let value = php::trim(value_str(attr.get_s(&self.attr).unwrap())).to_string();
        attr.remove_s(&self.attr);
        let value = if !self.case_sensitive { php::strtolower(&value) } else { value };
        let css = match self.enum_to_css.get(&Key::from_str(&value)) {
            None => return attr,
            Some(c) => c.clone(),
        };
        prepend_css(&mut attr, &css);
        attr
    }
}
