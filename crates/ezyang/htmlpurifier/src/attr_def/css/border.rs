//! `HTMLPurifier_AttrDef_CSS_Border`: validates the border property as defined by CSS.

use crate::attr_def::{munge_rgb, parse_cdata, AttrDef, AttrDefBase, AttrDefRef};
use crate::config::Config;
use crate::context::Context;
use crate::php::{self, PArray};

/// `HTMLPurifier_AttrDef_CSS_Border`
#[derive(Clone)]
pub struct Border {
    base: AttrDefBase,
    /// Local copy of properties this property is shorthand for.
    info: Vec<(&'static str, AttrDefRef)>,
}

impl Border {
    /// `new HTMLPurifier_AttrDef_CSS_Border($config)` (from the CSS definition's info)
    pub fn new(def_info: &PArray<AttrDefRef>) -> Self {
        let keys = ["border-width", "border-style", "border-top-color"];
        let info = keys.iter().map(|k| (*k, def_info.get_s(k).cloned().expect("CSS border component"))).collect();
        Border { base: AttrDefBase::default(), info }
    }
}

impl AttrDef for Border {
    crate::attr_def_common!();
    fn validate(&self, string: &str, config: &Config, context: &Context) -> Option<String> {
        let string = parse_cdata(string);
        let string = munge_rgb(&string);
        let mut done: Vec<&str> = Vec::new(); // segments we've finished
        let mut ret = String::new(); // return value
        for bit in string.split(' ') {
            for (propname, validator) in &self.info {
                if done.contains(propname) {
                    continue;
                }
                if let Some(r) = validator.validate(bit, config, context) {
                    ret.push_str(&r);
                    ret.push(' ');
                    done.push(propname);
                    break;
                }
            }
        }
        Some(php::rtrim(&ret).to_string())
    }
}
