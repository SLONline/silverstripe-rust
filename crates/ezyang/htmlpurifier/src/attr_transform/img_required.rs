//! `HTMLPurifier_AttrTransform_ImgRequired`: transform that supplies default values for the src and alt
//! attributes in img tags, as well as prevents the img tag from being removed because of a missing alt tag.
//! This needs to be registered as both a pre and post attribute transform.

use crate::attr_transform::{isset, value_str, AttrTransform};
use crate::config::Config;
use crate::context::Context;
use crate::php::{PArray, Value};

/// `HTMLPurifier_AttrTransform_ImgRequired`
#[derive(Clone, Default)]
pub struct ImgRequired;

/// `basename($path)`
pub fn basename(path: &str) -> String {
    let p = path.trim_end_matches('/');
    match p.rfind('/') {
        Some(i) => p[i + 1..].to_string(),
        None => p.to_string(),
    }
}

impl AttrTransform for ImgRequired {
    fn transform(&self, mut attr: PArray<String>, config: &Config, _context: &Context) -> PArray<String> {
        let mut src = true;
        if !isset(&attr, "src") {
            if config.get_bool("Core.RemoveInvalidImg") {
                return attr;
            }
            attr.set("src", config.get("Attr.DefaultInvalidImage").to_php_string());
            src = false;
        }
        if !isset(&attr, "alt") {
            if src {
                let alt = config.get("Attr.DefaultImageAlt");
                if alt == Value::Null {
                    let s = basename(value_str(attr.get_s("src").unwrap()));
                    attr.set("alt", s);
                } else {
                    attr.set("alt", alt.to_php_string());
                }
            } else {
                attr.set("alt", config.get("Attr.DefaultInvalidImageAlt").to_php_string());
            }
        }
        attr
    }
}
