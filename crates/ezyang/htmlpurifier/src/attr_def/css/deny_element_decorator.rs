//! `HTMLPurifier_AttrDef_CSS_DenyElementDecorator`: decorator which enables CSS properties to be
//! disabled for specific elements.

use crate::attr_def::{AttrDef, AttrDefBase, AttrDefRef};
use crate::config::Config;
use crate::context::Context;

/// `HTMLPurifier_AttrDef_CSS_DenyElementDecorator`
#[derive(Clone)]
pub struct DenyElementDecorator {
    base: AttrDefBase,
    /// the decorated definition
    pub def: AttrDefRef,
    /// the element the property is denied for
    pub element: String,
}

impl DenyElementDecorator {
    /// `new HTMLPurifier_AttrDef_CSS_DenyElementDecorator($def, $element)`
    pub fn new(def: AttrDefRef, element: &str) -> Self {
        DenyElementDecorator { base: AttrDefBase::default(), def, element: element.to_string() }
    }
}

impl AttrDef for DenyElementDecorator {
    crate::attr_def_common!();
    /// Checks if CurrentToken is set and equal to $this->element
    fn validate(&self, string: &str, config: &Config, context: &Context) -> Option<String> {
        if let Some(token) = context.current_token.try_get().flatten() {
            if crate::php::loose_eq_str(&token.borrow().name, &self.element) {
                return None;
            }
        }
        self.def.validate(string, config, context)
    }
}
