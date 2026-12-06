//! `HTMLPurifier_Injector_DisplayLinkURI`: injector that displays the URL of an anchor instead of
//! linking to it, in addition to showing the text of the link.

use crate::attr_transform::{isset, value_str};
use crate::config::Config;
use crate::context::Context;
use crate::injector::{Injector, InjectorBase, Needed, TokenResult};
use crate::token;

/// `HTMLPurifier_Injector_DisplayLinkURI`
pub struct DisplayLinkURI {
    base: InjectorBase,
}

impl Default for DisplayLinkURI {
    fn default() -> Self {
        Self::new()
    }
}

impl DisplayLinkURI {
    /// `new HTMLPurifier_Injector_DisplayLinkURI()`
    pub fn new() -> Self {
        DisplayLinkURI { base: InjectorBase::new("DisplayLinkURI", Needed::elements(&["a"])) }
    }
}

impl Injector for DisplayLinkURI {
    fn base(&self) -> &InjectorBase {
        &self.base
    }
    fn base_mut(&mut self) -> &mut InjectorBase {
        &mut self.base
    }
    fn handle_element(&mut self, _token: &mut TokenResult, _config: &Config, _context: &Context) {}
    fn handle_end(&mut self, token: &mut TokenResult, _config: &Config, _context: &Context) {
        let Some(tok) = token.token().cloned() else { return };
        let start = tok.borrow().start.clone();
        let Some(start) = start else { return };
        if isset(&start.borrow().attr, "href") {
            let url = start.borrow_mut().attr.remove_s("href").unwrap();
            let url = value_str(&url).to_string();
            *token = TokenResult::list(vec![tok, token::text::make(&format!(" ({url})"))]);
        } else {
            // nothing to display
        }
    }
}
