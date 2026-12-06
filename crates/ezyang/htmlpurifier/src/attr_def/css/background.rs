//! `HTMLPurifier_AttrDef_CSS_Background`: validates shorthand CSS property background.

use crate::attr_def::{munge_rgb, parse_cdata, AttrDef, AttrDefBase, AttrDefRef};
use crate::config::Config;
use crate::context::Context;
use crate::php::PArray;

/// `HTMLPurifier_AttrDef_CSS_Background`
#[derive(Clone)]
pub struct Background {
    base: AttrDefBase,
    /// Local copy of component validators.
    info: Vec<(&'static str, AttrDefRef)>,
}

impl Background {
    /// `new HTMLPurifier_AttrDef_CSS_Background($config)`: takes the component validators from the CSS
    /// definition's info (the definition being set up)
    pub fn new(def_info: &PArray<AttrDefRef>) -> Self {
        let keys = [
            "background-color",
            "background-image",
            "background-repeat",
            "background-attachment",
            "background-position",
            "background-size",
        ];
        let info = keys.iter().map(|k| (*k, def_info.get_s(k).cloned().expect("CSS background component"))).collect();
        Background { base: AttrDefBase::default(), info }
    }
    fn info(&self, k: &str) -> &AttrDefRef {
        &self.info.iter().find(|(n, _)| *n == k).unwrap().1
    }
}

impl AttrDef for Background {
    crate::attr_def_common!();
    fn validate(&self, string: &str, config: &Config, context: &Context) -> Option<String> {
        // regular pre-processing
        let string = parse_cdata(string);
        if string.is_empty() {
            return None;
        }
        // munge rgb() decl if necessary
        let string = munge_rgb(&string);
        // assumes URI doesn't have spaces in it
        let bits = string.split(' '); // bits to process
        let keys = ["color", "image", "repeat", "attachment", "position", "size"];
        let mut caught: [Option<String>; 6] = Default::default();
        let mut i = 0; // number of catches
        for bit in bits {
            if bit.is_empty() {
                continue;
            }
            for (idx, key) in keys.iter().enumerate() {
                let r = if *key != "position" {
                    if caught[idx].is_some() {
                        continue;
                    }
                    self.info(&format!("background-{key}")).validate(bit, config, context)
                } else {
                    Some(bit.to_string())
                };
                let r = match r {
                    None => continue,
                    Some(r) => r,
                };
                if *key == "position" {
                    let c = caught[idx].get_or_insert_with(String::new);
                    c.push_str(&r);
                    c.push(' ');
                } else {
                    caught[idx] = Some(r);
                }
                i += 1;
                break;
            }
        }
        if i == 0 {
            return None;
        }
        if let Some(p) = &caught[4] {
            caught[4] = self.info("background-position").validate(p, config, context);
        }
        let ret: Vec<String> = caught.into_iter().flatten().collect();
        if ret.is_empty() {
            return None;
        }
        Some(ret.join(" "))
    }
}
