//! `HTMLPurifier_AttrTransform`: processes an entire attribute array for corrections needing multiple
//! values.
//!
//! Occasionally, a certain attribute will need to be removed and popped onto another value. Instead of
//! creating a complex return syntax for HTMLPurifier_AttrDef, we just pass the whole attribute array to a
//! specialized object and have that do the work. This means that the transformation is applied to the
//! whole token, including the values for non-validated attributes.
//!
//! Attribute values are strings; `null` and `false`, which a few transforms store, are kept as the
//! sentinels [`ATTR_NULL`] and [`ATTR_FALSE`] (`isset()` is false for the first, true for the second; both
//! print as an empty string).

pub mod background;
pub mod bdo_dir;
pub mod bg_color;
pub mod bool_to_css;
pub mod border;
pub mod enum_to_css;
pub mod img_required;
pub mod img_space;
pub mod input;
pub mod lang;
pub mod length;
pub mod name;
pub mod name_sync;
pub mod nofollow;
pub mod safe_embed;
pub mod safe_object;
pub mod safe_param;
pub mod script_required;
pub mod target_blank;
pub mod target_noopener;
pub mod target_noreferrer;
pub mod textarea;

use std::rc::Rc;

use crate::config::Config;
use crate::context::Context;
use crate::php::PArray;

/// a null attribute value
pub const ATTR_NULL: &str = "\u{0}\u{1}null";
/// a false attribute value
pub const ATTR_FALSE: &str = "\u{0}\u{1}false";

/// A shared attribute transformation
pub type AttrTransformRef = Rc<dyn AttrTransform>;

/// `HTMLPurifier_AttrTransform` (abstract)
pub trait AttrTransform {
    /// Abstract: makes changes to the attributes dependent on multiple values.
    fn transform(&self, attr: PArray<String>, config: &Config, context: &Context) -> PArray<String>;
}

/// `isset($attr[$key])`
pub fn isset(attr: &PArray<String>, key: &str) -> bool {
    matches!(attr.get_s(key), Some(v) if v != ATTR_NULL)
}

/// a stored attribute value as PHP prints or compares it: null and false are ''
pub fn value_str(v: &str) -> &str {
    if v == ATTR_NULL || v == ATTR_FALSE { "" } else { v }
}

/// Prepends CSS properties to the style attribute, creating the attribute if it doesn't exist.
pub fn prepend_css(attr: &mut PArray<String>, css: &str) {
    let current = if isset(attr, "style") { attr.get_s("style").cloned().unwrap() } else { String::new() };
    let current = value_str(&current).to_string();
    attr.set("style", format!("{css}{current}"));
}

/// Retrieves and removes an attribute (None when it is not set)
pub fn confiscate_attr(attr: &mut PArray<String>, key: &str) -> Option<String> {
    if !isset(attr, key) {
        return None;
    }
    attr.remove_s(key)
}
