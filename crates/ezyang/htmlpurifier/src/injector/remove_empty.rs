//! `HTMLPurifier_Injector_RemoveEmpty`

use crate::attr_transform::isset;
use crate::attr_validator::AttrValidator;
use crate::config::Config;
use crate::context::Context;
use crate::injector::{Injector, InjectorBase, TokenResult};
use crate::php::{self, PArray, Value};

/// `HTMLPurifier_Injector_RemoveEmpty`
pub struct RemoveEmpty {
    base: InjectorBase,
    remove_nbsp: bool,
    remove_nbsp_exceptions: PArray<bool>,
    /// Cached contents of %AutoFormat.RemoveEmpty.Predicate
    exclude: PArray<Vec<String>>,
}

impl Default for RemoveEmpty {
    fn default() -> Self {
        Self::new()
    }
}

impl RemoveEmpty {
    /// `new HTMLPurifier_Injector_RemoveEmpty()`
    pub fn new() -> Self {
        RemoveEmpty { base: InjectorBase::new("", Vec::new()), remove_nbsp: false, remove_nbsp_exceptions: PArray::new(), exclude: PArray::new() }
    }
}

impl Injector for RemoveEmpty {
    fn base(&self) -> &InjectorBase {
        &self.base
    }
    fn base_mut(&mut self) -> &mut InjectorBase {
        &mut self.base
    }
    fn prepare(&mut self, config: &Config, context: &Context) -> Option<String> {
        self.base.prepare(config, context);
        self.remove_nbsp = config.get_bool("AutoFormat.RemoveEmpty.RemoveNbsp");
        self.remove_nbsp_exceptions = config.get_lookup("AutoFormat.RemoveEmpty.RemoveNbsp.Exceptions");
        let mut exclude = PArray::new();
        if let Value::Arr(a) = config.get("AutoFormat.RemoveEmpty.Predicate") {
            for (key, attrs) in a.iter() {
                let list = match attrs {
                    Value::Arr(l) => l.values().map(|v| v.to_php_string()).collect(),
                    v => v.to_php_string().split(';').map(String::from).collect(),
                };
                exclude.set(key.clone(), list);
            }
        }
        self.exclude = exclude;
        // RemoveEmpty::prepare() returns nothing: the injector is never refused
        None
    }

    fn handle_element(&mut self, token: &mut TokenResult, config: &Config, context: &Context) {
        let Some(tok) = token.token().cloned() else { return };
        if !tok.borrow().is_start() {
            return;
        }
        let name = tok.borrow().name.clone();
        let zipper = context.input_zipper.get();
        let mut next: Option<crate::token::TokenRef> = None;
        let mut deleted: i64 = 1; // the current tag
        {
            let z = zipper.borrow();
            let mut i = z.back.len() as i64 - 1;
            while i >= 0 {
                let n = z.back[i as usize].clone();
                next = Some(n.clone());
                let nb = n.borrow();
                if nb.is_text() {
                    if nb.is_whitespace {
                        i -= 1;
                        deleted += 1;
                        continue;
                    }
                    if self.remove_nbsp && !self.remove_nbsp_exceptions.has_s(&name) {
                        let plain = nb.data.replace('\u{a0}', "");
                        let is_ws_or_nbsp = plain.is_empty() || php::ctype_space(&plain);
                        if is_ws_or_nbsp {
                            i -= 1;
                            deleted += 1;
                            continue;
                        }
                    }
                }
                break;
            }
        }
        let close = match &next {
            None => true,
            Some(n) => {
                let n = n.borrow();
                n.is_end() && n.name == name
            }
        };
        if close {
            AttrValidator::new().validate_token(&tok, config, context);
            tok.borrow_mut().armor.set("ValidateAttributes", true);
            if let Some(list) = self.exclude.get_s(&name) {
                let mut r = true;
                for elem in list {
                    if !isset(&tok.borrow().attr, elem) {
                        r = false;
                    }
                }
                if r {
                    return;
                }
            }
            if isset(&tok.borrow().attr, "id") || isset(&tok.borrow().attr, "name") {
                return;
            }
            *token = TokenResult::Int(deleted + 1);
            let z = zipper.borrow();
            let c = z.front.len();
            let mut b = 0;
            while b < c {
                let prev = z.front[b].borrow();
                if prev.is_text() && prev.is_whitespace {
                    b += 1;
                    continue;
                }
                break;
            }
            drop(z);
            // This is safe because we removed the token that triggered this.
            self.base.rewind_offset(b as i64 + deleted);
        }
    }
}
