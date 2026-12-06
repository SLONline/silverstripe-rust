//! `HTMLPurifier_AttrDef_CSS_ImportantDecorator`: decorator which enables !important to be used in CSS
//! values.

use crate::attr_def::{AttrDef, AttrDefBase, AttrDefRef};
use crate::config::Config;
use crate::context::Context;
use crate::php;

/// `HTMLPurifier_AttrDef_CSS_ImportantDecorator`
#[derive(Clone)]
pub struct ImportantDecorator {
    base: AttrDefBase,
    /// the decorated definition
    pub def: AttrDefRef,
    /// whether !important is allowed
    pub allow: bool,
}

impl ImportantDecorator {
    /// `new HTMLPurifier_AttrDef_CSS_ImportantDecorator($def, $allow)`
    pub fn new(def: AttrDefRef, allow: bool) -> Self {
        ImportantDecorator { base: AttrDefBase::default(), def, allow }
    }
}

impl AttrDef for ImportantDecorator {
    crate::attr_def_common!();
    /// Intercepts and removes !important if necessary
    fn validate(&self, string: &str, config: &Config, context: &Context) -> Option<String> {
        // test for ! and important tokens
        let mut string = php::trim(string).to_string();
        let mut is_important = false;
        // :TODO: optimization: test directly for !important and ! important
        if string.len() >= 9 && string.ends_with("important") {
            let temp = php::rtrim(&string[..string.len() - 9]).to_string();
            // use a temp, because we might want to restore important
            if !temp.is_empty() && temp.ends_with('!') {
                string = php::rtrim(&temp[..temp.len() - 1]).to_string();
                is_important = true;
            }
        }
        let result = self.def.validate(&string, config, context);
        if self.allow && is_important {
            // false . ' !important' is ' !important' in PHP
            return Some(format!("{} !important", result.unwrap_or_default()));
        }
        result
    }
}
