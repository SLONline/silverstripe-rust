//! `HTMLPurifier_AttrDef_CSS_ListStyle`: validates shorthand CSS property list-style.

use crate::attr_def::{parse_cdata, AttrDef, AttrDefBase, AttrDefRef};
use crate::config::Config;
use crate::context::Context;
use crate::php::{self, PArray};

/// `HTMLPurifier_AttrDef_CSS_ListStyle`
#[derive(Clone)]
pub struct ListStyle {
    base: AttrDefBase,
    /// Local copy of validators.
    info: Vec<(&'static str, AttrDefRef)>,
}

impl ListStyle {
    /// `new HTMLPurifier_AttrDef_CSS_ListStyle($config)` (from the CSS definition's info)
    pub fn new(def_info: &PArray<AttrDefRef>) -> Self {
        let keys = ["list-style-type", "list-style-position", "list-style-image"];
        let info = keys.iter().map(|k| (*k, def_info.get_s(k).cloned().expect("CSS list-style component"))).collect();
        ListStyle { base: AttrDefBase::default(), info }
    }
    fn info(&self, k: &str) -> &AttrDefRef {
        &self.info.iter().find(|(n, _)| *n == k).unwrap().1
    }
}

fn truthy(s: &Option<String>) -> bool {
    s.as_deref().map(|x| !x.is_empty() && x != "0").unwrap_or(false)
}

impl AttrDef for ListStyle {
    crate::attr_def_common!();
    fn validate(&self, string: &str, config: &Config, context: &Context) -> Option<String> {
        // regular pre-processing
        let string = parse_cdata(string);
        if string.is_empty() {
            return None;
        }
        // assumes URI doesn't have spaces in it
        let lower = php::strtolower(&string);
        let bits = lower.split(' '); // bits to process
        let keys = ["type", "position", "image"];
        let mut caught: [Option<String>; 3] = Default::default();
        let mut i = 0; // number of catches
        let mut none = false;
        for bit in bits {
            if i >= 3 {
                // optimization bit: PHP returns null here, which callers treat as an empty value
                return Some(String::new());
            }
            if bit.is_empty() {
                continue;
            }
            for (idx, key) in keys.iter().enumerate() {
                if caught[idx].is_some() {
                    continue;
                }
                let r = match self.info(&format!("list-style-{key}")).validate(bit, config, context) {
                    None => continue,
                    Some(r) => r,
                };
                if r == "none" {
                    if none {
                        continue;
                    } else {
                        none = true;
                    }
                    if *key == "image" {
                        continue;
                    }
                }
                caught[idx] = Some(r);
                i += 1;
                break;
            }
        }
        if i == 0 {
            return None;
        }
        let mut ret: Vec<String> = Vec::new();
        // construct type
        if truthy(&caught[0]) {
            ret.push(caught[0].clone().unwrap());
        }
        // construct image
        if truthy(&caught[2]) {
            ret.push(caught[2].clone().unwrap());
        }
        // construct position
        if truthy(&caught[1]) {
            ret.push(caught[1].clone().unwrap());
        }
        if ret.is_empty() {
            return None;
        }
        Some(ret.join(" "))
    }
}
