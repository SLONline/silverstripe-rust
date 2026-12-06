//! `HTMLPurifier_AttrValidator`: validates the attributes of a token. Doesn't manage required
//! attributes very well. The only reason we factored this out was because RemoveForeignElements also
//! needed it besides ValidateAttributes.

use std::cell::RefCell;
use std::rc::Rc;

use crate::attr_transform::{value_str, AttrTransformRef};
use crate::config::Config;
use crate::context::Context;
use crate::element_def::AttrSpec;
use crate::id_accumulator::IDAccumulator;
use crate::language::MessageArg;
use crate::php::{Level, PArray};
use crate::token::TokenRef;

/// `HTMLPurifier_AttrValidator`
#[derive(Default, Clone)]
pub struct AttrValidator;

/// `$a != $b` for two attribute arrays (loose comparison: same key/value pairs, in any order)
pub fn attrs_differ(a: &PArray<String>, b: &PArray<String>) -> bool {
    if a.len() != b.len() {
        return true;
    }
    for (k, v) in a.iter() {
        match b.get(k) {
            Some(w) if crate::php::loose_eq_str(v, w) => {}
            _ => return true,
        }
    }
    false
}

fn run_transforms(
    transforms: &PArray<AttrTransformRef>,
    mut attr: PArray<String>,
    config: &Config,
    context: &Context,
) -> PArray<String> {
    for (_, transform) in transforms.iter() {
        let o = attr.clone();
        attr = transform.transform(o.clone(), config, context);
        if let Some(e) = context.errors() {
            if attrs_differ(&attr, &o) {
                e.borrow_mut().send(
                    context,
                    Level::Notice,
                    "AttrValidator: Attributes transformed",
                    vec![MessageArg::Arr(o), MessageArg::Arr(attr.clone())],
                );
            }
        }
    }
    attr
}

impl AttrValidator {
    /// `new HTMLPurifier_AttrValidator()`
    pub fn new() -> Self {
        AttrValidator
    }

    /// Validates the attributes of a token, mutating it as necessary. that has valid tokens
    pub fn validate_token(&self, token: &TokenRef, config: &Config, context: &Context) {
        let definition = config.get_html_definition();

        // initialize IDAccumulator if necessary
        if context.id_accumulator.try_get().is_none() {
            let id_accumulator = IDAccumulator::build(config, context);
            context.id_accumulator.register(Rc::new(RefCell::new(id_accumulator)));
        }

        // initialize CurrentToken if necessary
        let current_token = context.current_token.try_get().flatten();
        if current_token.is_none() {
            context.current_token.register(Some(token.clone()));
        }

        {
            let t = token.borrow();
            if !t.is_start() && !t.is_empty() {
                return;
            }
        }

        // create alias to global definition array, see also $defs
        // DEFINITION CALL
        let d_defs = &definition.info_global_attr;

        // don't update token until the very end, to ensure an atomic update
        let mut attr = token.borrow().attr.clone();
        let name = token.borrow().name.clone();
        let Some(element) = definition.info.get_s(&name) else {
            crate::php::throw("Error", format!("Attempt to read property \"attr_transform_pre\" on null ({name})"));
        };

        // do global transformations (pre)
        // nothing currently utilizes this
        attr = run_transforms(&definition.info_attr_transform_pre, attr, config, context);

        // do local transformations only applicable to this element (pre)
        // ex. <p align="right"> to <p style="text-align:right;">
        attr = run_transforms(&element.attr_transform_pre, attr, config, context);

        // create alias to this element's attribute definition array, see
        // also $d_defs (global attribute definition array)
        // DEFINITION CALL
        let defs = &element.attr;

        // iterate through all the attribute keypairs
        // Watch out for name collisions. Key is $attr_key and value is $value
        context.current_attr.register(None);
        let snapshot: Vec<(crate::php::Key, String)> = attr.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
        for (attr_key, value) in snapshot {
            let key = attr_key.as_string();
            context.current_attr.set(Some(key.clone()));
            let value = value_str(&value).to_string();

            // call the definition
            let result = match defs.get(&attr_key) {
                Some(AttrSpec::False) => None,
                Some(AttrSpec::Def(d)) => {
                    // there is a local definition defined
                    // validate according to the element's definition
                    d.validate(&value, config, context)
                }
                _ => match d_defs.get(&attr_key) {
                    // there is a global definition defined, validate according
                    // to the global definition
                    Some(d) => d.validate(&value, config, context),
                    // system never heard of the attribute? DELETE!
                    None => None,
                },
            };

            // put the results into effect
            match result {
                None => {
                    // this is a generic error message that should replaced
                    // with more specific ones when possible
                    if let Some(e) = context.errors() {
                        e.borrow_mut().send(context, Level::Error, "AttrValidator: Attribute removed", Vec::new());
                    }

                    // remove the attribute
                    attr.remove(&attr_key);
                }
                Some(r) => {
                    // generally, if a substitution is happening, there
                    // was some sort of implicit correction going on. We'll
                    // delegate it to the attribute classes to say exactly what.

                    // simple substitution
                    attr.set(attr_key, r);
                }
            }

            // we'd also want slightly more complicated substitution
            // involving an array as the return value,
            // although we're not sure how colliding attributes would
            // resolve (certain ones would be completely overriden,
            // others would prepend themselves).
        }

        context.current_attr.destroy();

        // post transforms

        // global (error reporting untested)
        attr = run_transforms(&definition.info_attr_transform_post, attr, config, context);

        // local (error reporting untested)
        attr = run_transforms(&element.attr_transform_post, attr, config, context);

        token.borrow_mut().attr = attr;

        // destroy CurrentToken if we made it ourselves
        if current_token.is_none() {
            context.current_token.destroy();
        }
    }
}
