//! `HTMLPurifier_Injector_SafeObject`: adds important param elements to inside of object in order to
//! make things safe.

use crate::attr_transform::{isset, value_str, ATTR_NULL};
use crate::config::Config;
use crate::context::Context;
use crate::injector::{Injector, InjectorBase, Needed, TokenResult};
use crate::php::{self, PArray};
use crate::token::{self, TokenRef};

/// `HTMLPurifier_Injector_SafeObject`
pub struct SafeObject {
    base: InjectorBase,
    object_stack: Vec<TokenRef>,
    param_stack: Vec<PArray<bool>>,
    // Keep this synchronized with AttrTransform/SafeParam.php
    add_param: PArray<String>,
    allowed_param: PArray<bool>,
}

impl Default for SafeObject {
    fn default() -> Self {
        Self::new()
    }
}

impl SafeObject {
    /// `new HTMLPurifier_Injector_SafeObject()`
    pub fn new() -> Self {
        SafeObject {
            base: InjectorBase::new("SafeObject", Needed::elements(&["object", "param"])),
            object_stack: Vec::new(),
            param_stack: Vec::new(),
            add_param: PArray::from_pairs([("allowScriptAccess", "never".to_string()), ("allowNetworking", "internal".to_string())]),
            allowed_param: PArray::lookup(["wmode", "movie", "flashvars", "src", "allowfullscreen"]),
        }
    }
}

impl Injector for SafeObject {
    fn base(&self) -> &InjectorBase {
        &self.base
    }
    fn base_mut(&mut self) -> &mut InjectorBase {
        &mut self.base
    }
    fn prepare(&mut self, config: &Config, context: &Context) -> Option<String> {
        self.base.prepare(config, context);
        // SafeObject::prepare() returns nothing: the injector is never refused
        None
    }
    fn handle_element(&mut self, token: &mut TokenResult, _config: &Config, context: &Context) {
        let Some(tok) = token.token().cloned() else { return };
        let name = tok.borrow().name.clone();
        if name == "object" {
            self.object_stack.push(tok.clone());
            self.param_stack.push(PArray::new());
            let mut new = vec![tok.clone()];
            for (pname, value) in self.add_param.iter() {
                let mut attr = PArray::new();
                attr.set("name", pname.as_string());
                attr.set("value", value.clone());
                new.push(token::empty::make("param", attr));
            }
            *token = TokenResult::list(new);
        } else if name == "param" {
            let nesting = context.current_nesting.get();
            let parent_is_object = nesting.borrow().last().is_some_and(|t| t.borrow().name == "object");
            // We need this fix because YouTube doesn't supply a data attribute, which we need if a
            // type is specified. This is *very* Flash specific.
            if parent_is_object {
                let i = self.object_stack.len() - 1;
                if !isset(&tok.borrow().attr, "name") {
                    *token = TokenResult::False;
                    return;
                }
                let n = value_str(tok.borrow().attr.get_s("name").unwrap()).to_string();
                // We need this fix because YouTube doesn't supply a data attribute, which we need if a
                // type is specified. This is *very* Flash specific.
                if !isset(&self.object_stack[i].borrow().attr, "data") && (n == "movie" || n == "src") {
                    let value = tok.borrow().attr.get_s("value").cloned().unwrap_or_else(|| ATTR_NULL.to_string());
                    self.object_stack[i].borrow_mut().attr.set("data", value);
                }
                // Check if the parameter is the correct value but has not already been set (prevents
                // duplicates)
                if !self.param_stack[i].has_s(&n) && self.add_param.get_s(&n).is_some_and(|v| *v == n) {
                    // keep token, and add to param stack
                    self.param_stack[i].set(n.as_str(), true);
                } else if self.allowed_param.has_s(&php::strtolower(&n)) {
                    // keep token, don't do anything to it
                    // (could possibly check for duplicates here)
                    // Note: In principle, parameters should be case sensitive. But it seems that
                    // wmode, movie and flashvars are not.
                } else {
                    *token = TokenResult::False;
                }
            } else {
                // not directly inside an object, DENY!
                *token = TokenResult::False;
            }
        }
    }
    fn handle_end(&mut self, token: &mut TokenResult, _config: &Config, _context: &Context) {
        // This is the WRONG way of handling the object and param stacks; we should be inserting them
        // directly on the relevant object tokens so that the global stack handling handles it.
        let Some(tok) = token.token() else { return };
        if tok.borrow().name == "object" {
            self.object_stack.pop();
            self.param_stack.pop();
        }
    }
}
