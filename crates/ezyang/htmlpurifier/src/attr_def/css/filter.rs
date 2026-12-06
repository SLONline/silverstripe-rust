//! `HTMLPurifier_AttrDef_CSS_Filter`: microsoft's proprietary filter: CSS property
//!
//! Currently supports the alpha filter. In the future, this will probably need an extensible filter
//! framework.

use crate::attr_def::integer::Integer;
use crate::attr_def::{parse_cdata, AttrDef, AttrDefBase};
use crate::config::Config;
use crate::context::Context;
use crate::php;

/// `HTMLPurifier_AttrDef_CSS_Filter`
#[derive(Clone, Default)]
pub struct Filter {
    base: AttrDefBase,
    int_validator: Integer,
}

impl Filter {
    /// `new HTMLPurifier_AttrDef_CSS_Filter()`
    pub fn new() -> Self {
        Filter { base: AttrDefBase::default(), int_validator: Integer::new(true, true, true) }
    }
}

impl AttrDef for Filter {
    crate::attr_def_common!();
    fn validate(&self, value: &str, _config: &Config, _context: &Context) -> Option<String> {
        let value = parse_cdata(value);
        if value == "none" {
            return Some(value);
        }
        // if we looked at the documentation, we would find that the syntax for the filter is quite
        // different
        let function_length = php::strcspn(&value, "(", 0);
        let function = php::trim(php::substr_bytes(&value, 0, function_length)).to_string();
        if function != "alpha" && function != "Alpha" && function != "progid:DXImageTransform.Microsoft.Alpha" {
            return None;
        }
        let cursor = function_length + 1;
        let parameters_length = php::strcspn(&value, ")", cursor);
        let parameters = php::substr_bytes(&value, cursor, cursor + parameters_length);
        let params = parameters.split(',');
        let mut ret_params: Vec<String> = Vec::new();
        let mut lookup: Vec<String> = Vec::new();
        for param in params {
            // `list($key, $value) = explode('=', $param)`: a missing value is null (a warning in PHP)
            let mut kv = param.split('=');
            let key = php::trim(kv.next().unwrap_or("")).to_string();
            let value = php::trim(kv.next().unwrap_or("")).to_string();
            if lookup.contains(&key) {
                continue;
            }
            if key != "opacity" {
                continue;
            }
            let mut value = match self.int_validator.validate_integer(&value) {
                None => continue,
                Some(v) => v,
            };
            let int = php::to_int(&value);
            if int > 100 {
                value = "100".into();
            }
            if int < 0 {
                value = "0".into();
            }
            ret_params.push(format!("{key}={value}"));
            lookup.push(key);
        }
        let ret_parameters = ret_params.join(",");
        Some(format!("{function}({ret_parameters})"))
    }
}
