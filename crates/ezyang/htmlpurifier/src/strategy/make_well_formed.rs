//! `HTMLPurifier_Strategy_MakeWellFormed`: takes tokens makes them well formed (balance end tags, etc.)
//!
//! Specification for offset handling. Let's call the token currently being processed "current".
//! - If the token is a text token, the injector's handleText() is called with the token. Text tokens
//!   are processed by injectors only once.
//! - If the token is a start or empty token, handleElement() is called. The injector may rewind with
//!   rewindOffset(); `rewind` and `skip` keep each injector from reprocessing its own output.

use std::cell::RefCell;
use std::rc::Rc;

use crate::config::Config;
use crate::context::Context;
use crate::exception;
use crate::generator::Generator;
use crate::injector::{self, InjectorRef, TokenResult};
use crate::language::MessageArg;
use crate::php::{self, Key, Level, Value};
use crate::strategy::Strategy;
use crate::token::{self, TokenRef};
use crate::zipper::Zipper;

/// `HTMLPurifier_Strategy_MakeWellFormed`
#[derive(Default)]
pub struct MakeWellFormed {
    /// Current token; the hole of the zipper.
    token: Option<TokenRef>,
    /// Zipper managing the true state.
    zipper: Option<Rc<RefCell<Zipper<TokenRef>>>>,
    /// Current nesting of elements.
    stack: Option<Rc<RefCell<Vec<TokenRef>>>>,
    /// Injectors active in this stream processing.
    injectors: Vec<InjectorRef>,
}

fn is_tag(t: &Option<TokenRef>) -> bool {
    t.as_ref().is_some_and(|t| t.borrow().is_tag)
}

impl MakeWellFormed {
    fn zipper(&self) -> Rc<RefCell<Zipper<TokenRef>>> {
        self.zipper.clone().unwrap()
    }

    /// Processes arbitrary token values for complicated substitution patterns. In general:
    ///
    /// If $token is an array, it is a list of tokens to substitute for the current token. These tokens
    /// then get individually processed. If there is a leading integer in the list, that integer
    /// determines how many tokens from the stream should be removed.
    ///
    /// If $token is a regular token, it is swapped with the current token.
    ///
    /// If $token is false, the current token is deleted.
    ///
    /// If $token is an integer, that number of tokens (with the first token being the current one) will
    /// be deleted.
    fn process_token(&mut self, token: TokenResult, injector: i64) -> Option<TokenRef> {
        // normalize forms of token
        let (delete, list) = match token {
            TokenResult::Obj(t) => (1, vec![t]),
            TokenResult::Int(n) => (n, Vec::new()),
            TokenResult::False => (1, Vec::new()),
            TokenResult::Arr(Some(n), l) => (n, l),
            TokenResult::Arr(None, l) => (1, l),
        };
        if delete == 0 {
            exception::throw("Deleting zero tokens is not valid");
        }

        // $token is now an array with the following form:
        // array(number nodes to delete, new node 1, new node 2, ...)
        let zipper = self.zipper();
        let (old, r) = zipper.borrow_mut().splice(self.token.clone(), delete.max(0) as usize, list.clone());

        if injector > -1 {
            // See Note [Injector skips]
            // Determine appropriate skips.  Here's what the code does:
            //  *If* we deleted one or more tokens, copy the skips
            //  of those tokens into the skips of the new tokens (in $token).
            //  Also, mark the newly inserted tokens as having come from
            //  $injector.
            let oldskip = old.first().map(|t| t.borrow().skip.clone()).unwrap_or_default();
            for object in &list {
                let mut o = object.borrow_mut();
                o.skip = oldskip.clone();
                o.skip.set(Key::I(injector), true);
            }
        }

        r
    }

    /// Inserts a token before the current token. Cursor now points to this token. You must reprocess
    /// after this.
    fn insert_before(&mut self, token: TokenRef) -> Option<TokenRef> {
        // NB not $this->zipper->insertBefore(), due to positioning
        // differences
        let zipper = self.zipper();
        let splice = zipper.borrow_mut().splice(self.token.clone(), 0, vec![token]);
        splice.1
    }

    /// Removes current token. Cursor now points to new token occupying previously occupied space. You
    /// must reprocess after this.
    fn remove(&mut self) -> Option<TokenRef> {
        self.zipper().borrow_mut().delete()
    }

    fn send(context: &Context, level: Level, msg: &str, args: Vec<MessageArg>) {
        if let Some(e) = context.errors() {
            e.borrow_mut().send(context, level, msg, args);
        }
    }
}

impl Strategy for MakeWellFormed {
    fn execute(&mut self, tokens: Vec<TokenRef>, config: &Config, context: &Context) -> Vec<TokenRef> {
        let definition = config.get_html_definition();

        // local variables
        let generator = Generator::new(config, context);
        let escape_invalid_tags = config.get_bool("Core.EscapeInvalidTags");
        // used for autoclose early abortion
        let parent_def = definition.info_parent_def.as_ref().expect("info_parent_def");
        let global_parent_allowed_elements = parent_def.child.def().expect("parent child").get_allowed_elements(config);
        let e = context.errors().is_some();
        let mut i: Option<usize> = None; // injector index
        let (zipper, token) = Zipper::from_array(tokens);
        let Some(token) = token else {
            return Vec::new();
        };
        let mut reprocess = false; // whether or not to reprocess the same token

        // member variables
        let stack = Rc::new(RefCell::new(Vec::new()));
        let zipper = Rc::new(RefCell::new(zipper));
        self.stack = Some(stack.clone());
        self.token = Some(token);
        self.zipper = Some(zipper.clone());

        // context variables
        context.current_nesting.register(stack.clone());
        context.input_zipper.register(zipper.clone());
        context.current_token.register(self.token.clone());

        // -- begin INJECTOR --

        self.injectors = Vec::new();

        let mut injectors = config.get_batch("AutoFormat").unwrap_or_default();
        let def_injectors = definition.info_injector.clone();
        let custom_injectors = injectors.remove_s("Custom").unwrap_or(Value::Null);

        for (injector, b) in injectors.iter() {
            // XXX: Fix with a legitimate lookup table of enabled filters
            let injector = injector.as_string();
            if injector.contains('.') {
                continue;
            }
            if !b.truthy() {
                continue;
            }
            match injector::create(&injector) {
                Some(i) => self.injectors.push(i),
                None => php::throw("Error", format!("Class \"HTMLPurifier_Injector_{injector}\" not found")),
            }
        }
        for (_, injector) in def_injectors.iter() {
            self.injectors.push(injector.clone());
        }
        if let Value::Arr(custom) = &custom_injectors {
            for (_, injector) in custom.iter() {
                if !injector.truthy() {
                    continue;
                }
                match injector {
                    Value::Str(name) => match injector::create(name) {
                        Some(i) => self.injectors.push(i),
                        None => php::throw("Error", format!("Class \"HTMLPurifier_Injector_{name}\" not found")),
                    },
                    Value::Obj(o) => {
                        if let Some(i) = o.0.downcast_ref::<InjectorRef>() {
                            self.injectors.push(i.clone());
                        }
                    }
                    _ => {}
                }
            }
        }

        // give the injectors references to the definition and context
        // variables for performance reasons
        let snapshot = self.injectors.clone();
        for (ix, injector) in snapshot.iter().enumerate() {
            let error = injector.borrow_mut().prepare(config, context);
            let Some(error) = error.filter(|e| !e.is_empty()) else {
                continue;
            };
            if ix < self.injectors.len() {
                self.injectors.remove(ix); // rm the injector
            }
            let name = injector.borrow().base().name.clone();
            php::trigger_error(format!("Cannot enable {name} injector because {error} is not allowed"), Level::UserWarning);
        }

        // -- end INJECTOR --

        // a note on reprocessing:
        //      In order to reduce code duplication, whenever some code needs
        //      to make HTML changes in order to make things "correct", the
        //      new HTML gets sent through the purifier, regardless of its
        //      status. This means that if we add a start token, because it
        //      was totally necessary, we don't have to update nesting; we just
        //      punt ($reprocess = true; continue;) and it does that for us.

        // isset is in loop because $tokens size changes during loop exec
        let mut first = true;
        loop {
            if !first {
                if reprocess {
                    reprocess = false;
                } else {
                    let t = self.token.take();
                    self.token = zipper.borrow_mut().next(t);
                }
            }
            first = false;

            // check for a rewind
            if let Some(ii) = i {
                // possibility: disable rewinding if the current token has a
                // rewind set on it already. This would offer protection from
                // infinite loop, but might hinder some advanced rewinding.
                let rewind_offset = self.injectors[ii].borrow_mut().base_mut().get_rewind_offset();
                if let Some(rewind_offset) = rewind_offset {
                    for _ in 0..rewind_offset.max(0) {
                        if zipper.borrow().front.is_empty() {
                            break;
                        }
                        let t = self.token.take();
                        self.token = zipper.borrow_mut().prev(t);
                        // indicate that other injectors should not process this token,
                        // but we need to reprocess it.  See Note [Injector skips]
                        let tok = self.token.clone().unwrap();
                        tok.borrow_mut().skip.remove(&Key::I(ii as i64));
                        tok.borrow_mut().rewind = Some(ii as i64);
                        let (is_start, is_end) = {
                            let t = tok.borrow();
                            (t.is_start(), t.is_end())
                        };
                        if is_start {
                            stack.borrow_mut().pop();
                        } else if is_end {
                            let start = tok.borrow().start.clone();
                            if let Some(s) = start {
                                stack.borrow_mut().push(s);
                            }
                        }
                    }
                }
                i = None;
            }

            context.current_token.set(self.token.clone());

            // handle case of document end
            let Some(tok) = self.token.clone() else {
                // kill processing if stack is empty
                if stack.borrow().is_empty() {
                    break;
                }

                // peek
                let top_nesting = stack.borrow().last().cloned().unwrap();

                // send error [TagClosedSuppress]
                if e && !top_nesting.borrow().armor.has_s("MakeWellFormed_TagClosedError") {
                    Self::send(context, Level::Notice, "Strategy_MakeWellFormed: Tag closed by document end", vec![MessageArg::Token(top_nesting.clone())]);
                }

                // append, don't splice, since this is the end
                let name = top_nesting.borrow().name.clone();
                self.token = Some(token::end::make(&name));

                // punt!
                reprocess = true;
                continue;
            };

            //echo '<br>'; printZipper($zipper, $token);//printTokens($this->stack);
            //flush();

            // quick-check: if it's not a tag, no need to process
            if !is_tag(&self.token) {
                if tok.borrow().is_text() {
                    for (ii, injector) in self.injectors.clone().iter().enumerate() {
                        i = Some(ii);
                        if tok.borrow().skip.has(&Key::I(ii as i64)) {
                            continue;
                        }
                        let rewind = tok.borrow().rewind;
                        if rewind.is_some_and(|r| r != ii as i64) {
                            continue;
                        }
                        // XXX fuckup
                        let mut r = TokenResult::Obj(tok.clone());
                        injector.borrow_mut().handle_text(&mut r, config, context);
                        self.token = self.process_token(r, ii as i64);
                        reprocess = true;
                        break;
                    }
                }
                // another possibility is a comment
                continue;
            }

            let name = tok.borrow().name.clone();
            let type_: Option<String> = match definition.info.get_s(&name) {
                Some(d) => d.child.def().map(|c| c.type_().to_string()),
                // Type is unknown, treat accordingly
                None => None,
            };

            // quick tag checks: anything that's *not* an end tag
            let mut ok = false;
            let (is_start, is_empty) = {
                let t = tok.borrow();
                (t.is_start(), t.is_empty())
            };
            if type_.as_deref() == Some("empty") && is_start {
                // claims to be a start tag but is empty
                let t = tok.borrow();
                let new = token::empty::new(&t.name, t.attr.clone(), t.line, t.col, t.armor.clone()).into_ref();
                drop(t);
                self.token = Some(new);
                ok = true;
            } else if type_.as_deref().is_some_and(|t| !t.is_empty() && t != "empty") && is_empty {
                // claims to be empty but really is a start tag
                // NB: this assignment is required
                let old_token = tok.clone();
                self.token = Some(token::end::make(&name));
                let o = old_token.borrow();
                let new = token::start::new(&o.name, o.attr.clone(), o.line, o.col, o.armor.clone()).into_ref();
                drop(o);
                self.token = self.insert_before(new);
                // punt (since we had to modify the input stream in a non-trivial way)
                reprocess = true;
                continue;
            } else if is_empty {
                // real empty token
                ok = true;
            } else if is_start {
                // start tag

                // ...unless they also have to close their parent
                let parent = stack.borrow().last().cloned();
                if let Some(parent) = parent {
                    // Performance note: you might think that it's rather
                    // inefficient, recalculating the autoclose information
                    // for every tag that a token closes (since when we
                    // do an autoclose, we push a new token into the
                    // stream and then /process/ that, before
                    // re-processing this token.)  But this is
                    // necessary, because an injector can make an
                    // arbitrary transformations to the autoclosing
                    // tokens we introduce, so things may have changed
                    // in the meantime.  Also, doing the inefficient thing is
                    // "easy" to reason about (for certain perverse definitions
                    // of "easy")

                    let parent_name = parent.borrow().name.clone();
                    let mut parent_def = None;
                    let mut parent_elements = None;
                    let mut autoclose = false;
                    if let Some(pd) = definition.info.get_s(&parent_name) {
                        let pe = pd.child.def().expect("child").get_allowed_elements(config);
                        autoclose = !pe.has_s(&name);
                        parent_def = Some(pd);
                        parent_elements = Some(pe);
                    }

                    let token_def = definition.info.get_s(&name);
                    let wrap = token_def.and_then(|d| d.wrap.clone()).filter(|w| !w.is_empty());
                    if autoclose {
                        if let Some(wrapname) = &wrap {
                            // Check if an element can be wrapped by another
                            // element to make it valid in a context (for
                            // example, <ul><ul> needs a <li> in between)
                            let wrapdef = definition.info.get_s(wrapname).expect("wrap definition");
                            let elements = wrapdef.child.def().expect("child").get_allowed_elements(config);
                            if elements.has_s(&name) && parent_elements.as_ref().is_some_and(|p| p.has_s(wrapname)) {
                                let newtoken = token::start::make(wrapname, Default::default());
                                self.token = self.insert_before(newtoken);
                                reprocess = true;
                                continue;
                            }
                        }
                    }

                    let mut carryover = false;
                    if autoclose && parent_def.is_some_and(|d| d.formatting.unwrap_or(false)) {
                        carryover = true;
                    }

                    if autoclose {
                        // check if this autoclose is doomed to fail
                        // (this rechecks $parent, which his harmless)
                        let mut autoclose_ok = global_parent_allowed_elements.has_s(&name);
                        if !autoclose_ok {
                            for ancestor in stack.borrow().iter() {
                                let an = ancestor.borrow().name.clone();
                                let elements = definition
                                    .info
                                    .get_s(&an)
                                    .expect("ancestor definition")
                                    .child
                                    .def()
                                    .expect("child")
                                    .get_allowed_elements(config);
                                if elements.has_s(&name) {
                                    autoclose_ok = true;
                                    break;
                                }
                                if let Some(wrapname) = &wrap {
                                    let wrapdef = definition.info.get_s(wrapname).expect("wrap definition");
                                    let wrap_elements = wrapdef.child.def().expect("child").get_allowed_elements(config);
                                    if wrap_elements.has_s(&name) && elements.has_s(wrapname) {
                                        autoclose_ok = true;
                                        break;
                                    }
                                }
                            }
                        }
                        if autoclose_ok {
                            // errors need to be updated
                            let new_token = token::end::make(&parent_name);
                            new_token.borrow_mut().start = Some(parent.clone());
                            // [TagClosedSuppress]
                            if e && !parent.borrow().armor.has_s("MakeWellFormed_TagClosedError") {
                                if !carryover {
                                    Self::send(context, Level::Notice, "Strategy_MakeWellFormed: Tag auto closed", vec![MessageArg::Token(parent.clone())]);
                                } else {
                                    Self::send(context, Level::Notice, "Strategy_MakeWellFormed: Tag carryover", vec![MessageArg::Token(parent.clone())]);
                                }
                            }
                            if carryover {
                                let mut element = parent.borrow().clone();
                                // [TagClosedAuto]
                                element.armor.set("MakeWellFormed_TagClosedError", true);
                                element.carryover = Some(true);
                                let element = element.into_ref();
                                self.token = self.process_token(TokenResult::list(vec![new_token, tok.clone(), element]), -1);
                            } else {
                                self.token = self.insert_before(new_token);
                            }
                        } else {
                            self.token = self.remove();
                        }
                        reprocess = true;
                        continue;
                    }
                }
                ok = true;
            }

            if ok {
                let tok = self.token.clone().unwrap();
                context.current_token.set(Some(tok.clone()));
                for (ii, injector) in self.injectors.clone().iter().enumerate() {
                    i = Some(ii);
                    if tok.borrow().skip.has(&Key::I(ii as i64)) {
                        continue;
                    }
                    let rewind = tok.borrow().rewind;
                    if rewind.is_some_and(|r| r != ii as i64) {
                        continue;
                    }
                    let mut r = TokenResult::Obj(tok.clone());
                    injector.borrow_mut().handle_element(&mut r, config, context);
                    self.token = self.process_token(r, ii as i64);
                    reprocess = true;
                    break;
                }
                if !reprocess {
                    // ah, nothing interesting happened; do normal processing
                    let (is_start, is_end) = {
                        let t = tok.borrow();
                        (t.is_start(), t.is_end())
                    };
                    if is_start {
                        stack.borrow_mut().push(tok.clone());
                    } else if is_end {
                        exception::throw("Improper handling of end tag in start code; possible error in MakeWellFormed");
                    }
                }
                continue;
            }

            // sanity check: we should be dealing with a closing tag
            if !tok.borrow().is_end() {
                exception::throw("Unaccounted for tag token in input stream, bug in HTML Purifier");
            }

            // make sure that we have something open
            if stack.borrow().is_empty() {
                if escape_invalid_tags {
                    if e {
                        Self::send(context, Level::Warning, "Strategy_MakeWellFormed: Unnecessary end tag to text", Vec::new());
                    }
                    let html = generator.generate_from_token(&tok.borrow());
                    self.token = Some(token::text::make(&html));
                } else {
                    if e {
                        Self::send(context, Level::Warning, "Strategy_MakeWellFormed: Unnecessary end tag removed", Vec::new());
                    }
                    self.token = self.remove();
                }
                reprocess = true;
                continue;
            }

            // first, check for the simplest case: everything closes neatly.
            // Eventually, everything passes through here; if there are problems
            // we modify the input stream accordingly and then punt, so that
            // the tokens get processed again.
            let current_parent = stack.borrow_mut().pop().unwrap();
            if current_parent.borrow().name == name {
                tok.borrow_mut().start = Some(current_parent.clone());
                for (ii, injector) in self.injectors.clone().iter().enumerate() {
                    i = Some(ii);
                    if tok.borrow().skip.has(&Key::I(ii as i64)) {
                        continue;
                    }
                    let rewind = tok.borrow().rewind;
                    if rewind.is_some_and(|r| r != ii as i64) {
                        continue;
                    }
                    let mut r = TokenResult::Obj(tok.clone());
                    injector.borrow_mut().handle_end(&mut r, config, context);
                    self.token = self.process_token(r, ii as i64);
                    stack.borrow_mut().push(current_parent.clone());
                    reprocess = true;
                    break;
                }
                continue;
            }

            // okay, so we're trying to close the wrong tag

            // undo the pop previous pop
            stack.borrow_mut().push(current_parent);

            // scroll back the entire nest, trying to find our tag.
            // (feature could be to specify how far you'd like to go)
            let size = stack.borrow().len();
            // -2 because -1 is the last element, but we already checked that
            let mut skipped_tags: Option<Vec<TokenRef>> = None;
            for j in (0..size.saturating_sub(1)).rev() {
                if stack.borrow()[j].borrow().name == name {
                    skipped_tags = Some(stack.borrow()[j..].to_vec());
                    break;
                }
            }

            // we didn't find the tag, so remove
            let Some(skipped_tags) = skipped_tags else {
                if escape_invalid_tags {
                    if e {
                        Self::send(context, Level::Warning, "Strategy_MakeWellFormed: Stray end tag to text", Vec::new());
                    }
                    let html = generator.generate_from_token(&tok.borrow());
                    self.token = Some(token::text::make(&html));
                } else {
                    if e {
                        Self::send(context, Level::Warning, "Strategy_MakeWellFormed: Stray end tag removed", Vec::new());
                    }
                    self.token = self.remove();
                }
                reprocess = true;
                continue;
            };

            // do errors, in REVERSE $j order: a,b,c with </a></b></c>
            let c = skipped_tags.len();
            if e {
                for j in (1..c).rev() {
                    // notice we exclude $j == 0, i.e. the current ending tag, from
                    // the errors... [TagClosedSuppress]
                    if !skipped_tags[j].borrow().armor.has_s("MakeWellFormed_TagClosedError") {
                        Self::send(context, Level::Notice, "Strategy_MakeWellFormed: Tag closed by element end", vec![MessageArg::Token(skipped_tags[j].clone())]);
                    }
                }
            }

            // insert tags, in FORWARD $j order: c,b,a with </a></b></c>
            let mut replace = vec![tok.clone()];
            for skipped in skipped_tags.iter().skip(1) {
                // ...as well as from the insertions
                let sname = skipped.borrow().name.clone();
                let new_token = token::end::make(&sname);
                new_token.borrow_mut().start = Some(skipped.clone());
                replace.insert(0, new_token);
                if definition.info.get_s(&sname).is_some_and(|d| d.formatting.unwrap_or(false)) {
                    // [TagClosedAuto]
                    let mut element = skipped.borrow().clone();
                    element.carryover = Some(true);
                    element.armor.set("MakeWellFormed_TagClosedError", true);
                    replace.push(element.into_ref());
                }
            }
            self.token = self.process_token(TokenResult::list(replace), -1);
            reprocess = true;
            continue;
        }

        context.current_token.destroy();
        context.current_nesting.destroy();
        context.input_zipper.destroy();

        self.injectors = Vec::new();
        self.stack = None;
        let t = self.token.take();
        let out = zipper.borrow().to_array(t);
        self.zipper = None;
        out
    }
}
