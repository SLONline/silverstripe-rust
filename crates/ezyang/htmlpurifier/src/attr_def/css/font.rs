//! `HTMLPurifier_AttrDef_CSS_Font`: validates shorthand CSS property font.

use crate::attr_def::{parse_cdata, AttrDef, AttrDefBase, AttrDefRef};
use crate::config::Config;
use crate::context::Context;
use crate::php::{self, PArray};

/// `HTMLPurifier_AttrDef_CSS_Font`
#[derive(Clone)]
pub struct Font {
    base: AttrDefBase,
    /// Local copy of validators
    info: Vec<(&'static str, AttrDefRef)>,
}

impl Font {
    /// `new HTMLPurifier_AttrDef_CSS_Font($config)` (from the CSS definition's info)
    pub fn new(def_info: &PArray<AttrDefRef>) -> Self {
        let keys = ["font-style", "font-variant", "font-weight", "font-size", "line-height", "font-family"];
        let info = keys.iter().map(|k| (*k, def_info.get_s(k).cloned().expect("CSS font component"))).collect();
        Font { base: AttrDefBase::default(), info }
    }
    fn info(&self, k: &str) -> &AttrDefRef {
        &self.info.iter().find(|(n, _)| *n == k).unwrap().1
    }
}

impl AttrDef for Font {
    crate::attr_def_common!();
    fn validate(&self, string: &str, config: &Config, context: &Context) -> Option<String> {
        const SYSTEM_FONTS: &[&str] = &["caption", "icon", "menu", "message-box", "small-caption", "status-bar"];
        // regular pre-processing
        let string = parse_cdata(string);
        if string.is_empty() {
            return None;
        }
        // check if it's one of the keywords
        let lowercase_string = php::strtolower(&string);
        if SYSTEM_FONTS.contains(&lowercase_string.as_str()) {
            return Some(lowercase_string);
        }
        let bits: Vec<&str> = string.split(' ').collect(); // bits to process
        let mut stage = 0; // this indicates what we're looking for
        let mut caught: Vec<&str> = Vec::new(); // which stage 0 properties have we caught?
        let stage_1 = ["font-style", "font-variant", "font-weight"];
        let mut final_ = String::new(); // output
        let size = bits.len();
        // `$r` survives the stage 0 loop, as PHP's variable does
        let mut r: Option<String> = None;
        let mut i = 0;
        while i < size {
            if bits[i].is_empty() {
                i += 1;
                continue;
            }
            let mut fallthrough_to_1 = false;
            if stage == 0 {
                // attempting to catch font-style, font-variant or font-weight
                for validator_name in stage_1 {
                    if caught.contains(&validator_name) {
                        continue;
                    }
                    r = self.info(validator_name).validate(bits[i], config, context);
                    if let Some(v) = &r {
                        final_.push_str(v);
                        final_.push(' ');
                        caught.push(validator_name);
                        break;
                    }
                }
                // all three caught, continue on
                if caught.len() >= 3 {
                    stage = 1;
                }
                if r.is_some() {
                    i += 1;
                    continue;
                }
                fallthrough_to_1 = true;
            }
            if stage == 1 || fallthrough_to_1 {
                // attempting to catch font-size and perhaps line-height
                let mut found_slash = false;
                let font_size: &str;
                let mut line_height: Option<String>;
                if bits[i].contains('/') {
                    let mut parts = bits[i].split('/');
                    font_size = parts.next().unwrap_or("");
                    line_height = Some(parts.next().unwrap_or("").to_string());
                    if line_height.as_deref() == Some("") {
                        // ooh, there's a space after the slash!
                        line_height = None;
                        found_slash = true;
                    }
                } else {
                    font_size = bits[i];
                    line_height = None;
                }
                r = self.info("font-size").validate(font_size, config, context);
                if let Some(v) = &r {
                    final_.push_str(v);
                    // attempt to catch line-height
                    let mut j;
                    if line_height.is_none() {
                        // we need to scroll forward
                        j = i + 1;
                        while j < size {
                            if bits[j].is_empty() {
                                j += 1;
                                continue;
                            }
                            if bits[j] == "/" {
                                if found_slash {
                                    return None;
                                } else {
                                    found_slash = true;
                                    j += 1;
                                    continue;
                                }
                            }
                            line_height = Some(bits[j].to_string());
                            break;
                        }
                    } else {
                        // slash already found
                        found_slash = true;
                        j = i;
                    }
                    if found_slash {
                        i = j;
                        r = self.info("line-height").validate(line_height.as_deref().unwrap_or(""), config, context);
                        if let Some(v) = &r {
                            final_.push('/');
                            final_.push_str(v);
                        }
                    }
                    final_.push(' ');
                    stage = 2;
                    i += 1;
                    continue;
                }
                return None;
            }
            // stage 2: attempting to catch font-family
            let font_family = bits[i..size].join(" ");
            r = self.info("font-family").validate(&font_family, config, context);
            if let Some(v) = &r {
                final_.push_str(v);
                final_.push(' ');
                // processing completed successfully
                return Some(php::rtrim(&final_).to_string());
            }
            return None;
        }
        None
    }
}
