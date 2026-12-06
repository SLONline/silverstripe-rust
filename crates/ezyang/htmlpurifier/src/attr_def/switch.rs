//! `HTMLPurifier_AttrDef_Switch`: decorator that, depending on a token, switches between two definitions.

use crate::attr_def::{AttrDef, AttrDefBase, AttrDefRef};
use crate::config::Config;
use crate::context::Context;

/// `HTMLPurifier_AttrDef_Switch`
#[derive(Clone)]
pub struct Switch {
    base: AttrDefBase,
    tag: String,
    /// definition used when the current token is the tag
    with_tag: AttrDefRef,
    /// definition used otherwise
    without_tag: AttrDefRef,
}

impl Switch {
    /// `new HTMLPurifier_AttrDef_Switch($tag, $with_tag, $without_tag)`
    pub fn new(tag: &str, with_tag: AttrDefRef, without_tag: AttrDefRef) -> Self {
        Switch { base: AttrDefBase::default(), tag: tag.to_string(), with_tag, without_tag }
    }
}

impl AttrDef for Switch {
    crate::attr_def_common!();
    fn validate(&self, string: &str, config: &Config, context: &Context) -> Option<String> {
        let token = context.current_token.try_get().flatten();
        match token {
            Some(t) if t.borrow().name == self.tag => self.with_tag.validate(string, config, context),
            _ => self.without_tag.validate(string, config, context),
        }
    }
}
