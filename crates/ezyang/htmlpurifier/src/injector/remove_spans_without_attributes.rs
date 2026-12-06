//! `HTMLPurifier_Injector_RemoveSpansWithoutAttributes`: injector that removes spans with no attributes

use std::rc::Rc;

use crate::attr_validator::AttrValidator;
use crate::config::Config;
use crate::context::Context;
use crate::injector::{Injector, InjectorBase, Needed, TokenResult};
use crate::token::TokenRef;

/// `HTMLPurifier_Injector_RemoveSpansWithoutAttributes`
pub struct RemoveSpansWithoutAttributes {
    base: InjectorBase,
    attr_validator: AttrValidator,
    /// SplObjectStorage of end tokens marked for deletion
    mark_for_deletion: Vec<TokenRef>,
}

impl Default for RemoveSpansWithoutAttributes {
    fn default() -> Self {
        Self::new()
    }
}

impl RemoveSpansWithoutAttributes {
    /// `new HTMLPurifier_Injector_RemoveSpansWithoutAttributes()`
    pub fn new() -> Self {
        RemoveSpansWithoutAttributes {
            base: InjectorBase::new("RemoveSpansWithoutAttributes", Needed::elements(&["span"])),
            attr_validator: AttrValidator::new(),
            mark_for_deletion: Vec::new(),
        }
    }
}

impl Injector for RemoveSpansWithoutAttributes {
    fn base(&self) -> &InjectorBase {
        &self.base
    }
    fn base_mut(&mut self) -> &mut InjectorBase {
        &mut self.base
    }
    fn prepare(&mut self, config: &Config, context: &Context) -> Option<String> {
        self.attr_validator = AttrValidator::new();
        self.base.prepare(config, context)
    }
    fn handle_element(&mut self, token: &mut TokenResult, config: &Config, context: &Context) {
        let Some(tok) = token.token().cloned() else { return };
        {
            let t = tok.borrow();
            if t.name != "span" || !t.is_start() {
                return;
            }
        }

        // We need to validate the attributes now since this doesn't normally happen until after
        // MakeWellFormed. If all the attributes are removed the span needs to be removed too.
        self.attr_validator.validate_token(&tok, config, context);
        tok.borrow_mut().armor.set("ValidateAttributes", true);

        if !tok.borrow().attr.is_empty() {
            return;
        }

        let mut nesting = Some(0);
        let mut i = None;
        let mut current = None;
        while self.base.forward_until_end_token(context, &mut i, &mut current, &mut nesting) {}

        if let Some(c) = current {
            let is_span_end = {
                let c = c.borrow();
                c.is_end() && c.name == "span"
            };
            if is_span_end {
                // Mark closing span tag for deletion
                if !self.mark_for_deletion.iter().any(|t| Rc::ptr_eq(t, &c)) {
                    self.mark_for_deletion.push(c);
                }
                // Delete open span tag
                *token = TokenResult::False;
            }
        }
    }
    fn handle_end(&mut self, token: &mut TokenResult, _config: &Config, _context: &Context) {
        let Some(tok) = token.token().cloned() else { return };
        if let Some(pos) = self.mark_for_deletion.iter().position(|t| Rc::ptr_eq(t, &tok)) {
            self.mark_for_deletion.remove(pos);
            *token = TokenResult::False;
        }
    }
}
