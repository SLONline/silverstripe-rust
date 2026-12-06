//! `HTMLPurifier_Injector_AutoParagraph`: injector that auto paragraphs text in the root node based on
//! double-spacing.
//!
//! Todo: Ensure all states are unit tested, including variations as well.
//! Todo: Make a graph of the flow control for this Injector.

use crate::config::Config;
use crate::context::Context;
use crate::injector::{Injector, InjectorBase, Needed, TokenResult};
use crate::php;
use crate::token::{self, TokenRef};

/// `HTMLPurifier_Injector_AutoParagraph`
pub struct AutoParagraph {
    base: InjectorBase,
}

impl Default for AutoParagraph {
    fn default() -> Self {
        Self::new()
    }
}

impl AutoParagraph {
    /// `new HTMLPurifier_Injector_AutoParagraph()`
    pub fn new() -> Self {
        AutoParagraph { base: InjectorBase::new("AutoParagraph", Needed::elements(&["p"])) }
    }

    fn p_start(&self) -> TokenRef {
        let par = token::start::make("p", Default::default());
        par.borrow_mut().armor.set("MakeWellFormed_TagClosedError", true);
        par
    }

    fn nesting_empty(context: &Context) -> bool {
        context.current_nesting.try_get().is_none_or(|n| n.borrow().is_empty())
    }

    /// Splits up a text in paragraph tokens and appends them to the result stream that will replace the
    /// original
    fn split_text(&self, data: &str, result: &mut Vec<TokenRef>) {
        let raw_paragraphs: Vec<&str> = data.split("\n\n").collect();
        let mut paragraphs = Vec::new(); // without empty paragraphs
        let mut needs_start = false;
        let mut needs_end = false;

        let c = raw_paragraphs.len();
        if c == 1 {
            // There were no double-newlines, abort quickly. In theory this should never happen.
            result.push(token::text::make(data));
            return;
        }
        for (i, par) in raw_paragraphs.iter().enumerate() {
            if !php::trim(par).is_empty() {
                paragraphs.push(*par);
            } else if i == 0 {
                // Double newline at the front
                if result.is_empty() {
                    // The empty result indicates that the AutoParagraph injector did not add any start
                    // paragraph tokens. This means that we have been in a paragraph for a while, and the
                    // newline means we should start a new one.
                    result.push(token::end::make("p"));
                    result.push(token::text::make("\n\n"));
                    // However, the start token should only be added if there is more processing to be
                    // done (i.e. there are real paragraphs in here). If there are none, the next
                    // start paragraph tag will be handled by the next call to the injector
                    needs_start = true;
                } else {
                    // We just started a new paragraph! Reinstate a double-newline for presentation's
                    // sake, since it was in between the old paragraph and this new one.
                    result.insert(0, token::text::make("\n\n"));
                }
            } else if i + 1 == c {
                // Double newline at the end. There should be a trailing </p> when we're finally done.
                needs_end = true;
            }
        }

        // Check if this was just a giant blob of whitespace. Move this earlier, perhaps?
        if paragraphs.is_empty() {
            return;
        }

        // Add the start tag indicated by \n\n at the beginning of $data
        if needs_start {
            result.push(self.p_start());
        }

        // Append the paragraphs onto the result
        for par in paragraphs {
            result.push(token::text::make(par));
            result.push(token::end::make("p"));
            result.push(token::text::make("\n\n"));
            result.push(self.p_start());
        }

        // Remove trailing start token; Injector will handle this later if it was indeed needed. This
        // prevents from needing to do a lookahead, at the cost of a lookbehind later.
        result.pop();

        // If there is no need for an end tag, remove all of it and let MakeWellFormed close it later.
        if !needs_end {
            result.pop(); // removes \n\n
            result.pop(); // removes </p>
        }
    }

    /// Returns true if passed token is inline (and, ergo, allowed in paragraph tags)
    fn is_inline(&self, token: Option<&TokenRef>) -> bool {
        let name = token.map(|t| t.borrow().name.clone()).unwrap_or_default();
        self.base.def().info.get_s("p").and_then(|p| p.child.def()).is_some_and(|c| c.elements().has_s(&name))
    }

    /// Looks ahead in the token list and determines whether or not we need to insert a <p> tag.
    fn p_look_ahead(&self, context: &Context) -> bool {
        let current_token = context.current_token.try_get().flatten();
        let mut nesting = if current_token.is_some_and(|t| t.borrow().is_start()) { Some(1) } else { Some(0) };
        let mut ok = false;
        let mut i = None;
        let mut current = None;
        while self.base.forward_until_end_token(context, &mut i, &mut current, &mut nesting) {
            let result = self.check_needs_p(current.as_ref().unwrap());
            if let Some(r) = result {
                ok = r;
                break;
            }
        }
        ok
    }

    /// Determines if a particular token requires an earlier inline token to get a paragraph. This should
    /// be used with _forwardUntilEndToken
    fn check_needs_p(&self, current: &TokenRef) -> Option<bool> {
        let c = current.borrow();
        if c.is_start() {
            if !self.is_inline(Some(current)) {
                // <div>PAR1<div>
                //      ----
                // Terminate early, since we hit a block element
                return Some(false);
            }
        } else if c.is_text() && c.data.contains("\n\n") {
            // <div>PAR1<b>PAR1\n\nPAR2
            //      ----
            return Some(true);
        } else {
            // <div>PAR1<b>PAR1...
            //      ----
        }
        None
    }
}

impl Injector for AutoParagraph {
    fn base(&self) -> &InjectorBase {
        &self.base
    }
    fn base_mut(&mut self) -> &mut InjectorBase {
        &mut self.base
    }

    fn handle_text(&mut self, token: &mut TokenResult, _config: &Config, context: &Context) {
        let Some(tok) = token.token().cloned() else { return };
        let (text, is_whitespace) = {
            let t = tok.borrow();
            (t.data.clone(), t.is_whitespace)
        };
        // Does the current parent allow <p> tags?
        if self.base.allows_element("p", context) {
            if Self::nesting_empty(context) || text.contains("\n\n") {
                // State 1.1: ...    ^ (whitespace, then document end)
                //               ----
                // This is a degenerate case
                let mut i = None;
                let mut nesting = None;
                let mut current = None;
                if !self.base.forward_until_end_token(context, &mut i, &mut current, &mut nesting) && is_whitespace {
                    // State 1.1: ...    ^ (whitespace, then document end)
                    //               ----
                    // This is a degenerate case
                } else if !is_whitespace || self.is_inline(current.as_ref()) {
                    // State 1.2: PAR1
                    //            ----

                    // State 1.3: PAR1\n\nPAR2
                    //            ------------

                    // State 1.4: <div>PAR1\n\nPAR2 (see State 2)
                    //                 ------------
                    let mut result = vec![self.p_start()];
                    self.split_text(&text, &mut result);
                    *token = TokenResult::list(result);
                } else {
                    // State 1.5: \n<hr />
                    //            --
                }
            } else {
                // State 2:   <div>PAR1... (similar to 1.4)
                //                 ----

                // We're in an element that allows paragraph tags, but we're not sure if we're going to
                // need them.
                if self.p_look_ahead(context) {
                    // State 2.1: <div>PAR1<b>PAR1\n\nPAR2
                    //                 ----
                    // Note: This will always be the first child, since any previous inline element
                    // would have triggered this very same routine, and found the double newline. One
                    // possible exception would be a comment.
                    *token = TokenResult::list(vec![self.p_start(), tok.clone()]);
                } else {
                    // State 2.2.1: <div>PAR1<div>
                    //                   ----

                    // State 2.2.2: <div>PAR1<b>PAR1</b></div>
                    //                   ----
                }
            }
            // Is the current parent a <p> tag?
        } else if !Self::nesting_empty(context)
            && context.current_nesting.get().borrow().last().is_some_and(|t| t.borrow().name == "p")
        {
            // State 3.1: ...<p>PAR1
            //                  ----

            // State 3.2: ...<p>PAR1\n\nPAR2
            //                  ------------
            let mut result = Vec::new();
            self.split_text(&text, &mut result);
            *token = TokenResult::list(result);
        } else {
            // State 4.1: ...<b>PAR1
            //                  ----

            // State 4.2: ...<b>PAR1\n\nPAR2
            //                  ------------
        }
    }

    fn handle_element(&mut self, token: &mut TokenResult, _config: &Config, context: &Context) {
        let Some(tok) = token.token().cloned() else { return };
        // We don't have to check if we're already in a <p> tag for block tokens, because the tag would
        // have been auto-closed by MakeWellFormed.
        if self.base.allows_element("p", context) {
            if !Self::nesting_empty(context) {
                if self.is_inline(Some(&tok)) {
                    // State 1: <div>...<b>
                    //                  ---
                    // Check if this token is adjacent to the parent token (seek backwards until token
                    // isn't whitespace)
                    let mut i = None;
                    let mut prev = None;
                    self.base.backward(context, &mut i, &mut prev);

                    let prev_is_start = prev.as_ref().is_some_and(|p| p.borrow().is_start());
                    if !prev_is_start {
                        // Token wasn't adjacent
                        if prev.as_ref().is_some_and(|p| {
                            let p = p.borrow();
                            p.is_text() && php::substr(&p.data, -2, None) == "\n\n"
                        }) {
                            // State 1.1.4: <div><p>PAR1</p>\n\n<b>
                            //                                  ---
                            // Quite frankly, this should be handled by splitText
                            *token = TokenResult::list(vec![self.p_start(), tok.clone()]);
                        } else {
                            // State 1.1.1: <div><p>PAR1</p><b>
                            //                              ---
                            // State 1.1.2: <div><br /><b>
                            //                         ---
                            // State 1.1.3: <div>PAR<b>
                            //                      ---
                        }
                    } else {
                        // State 1.2.1: <div><b>
                        //                   ---
                        // Lookahead to see if <p> is needed.
                        if self.p_look_ahead(context) {
                            // State 1.3.1: <div><b>PAR1\n\nPAR2
                            //                   ---
                            *token = TokenResult::list(vec![self.p_start(), tok.clone()]);
                        } else {
                            // State 1.3.2: <div><b>PAR1</b></div>
                            //                   ---

                            // State 1.3.3: <div><b>PAR1</b><div></div>\n\n</div>
                            //                   ---
                        }
                    }
                } else {
                    // State 2.3: ...<div>
                    //               -----
                }
            } else {
                if self.is_inline(Some(&tok)) {
                    // State 3.1: <b>
                    //            ---
                    // This is where the {p} tag is inserted, not reflected in inputTokens yet, however.
                    *token = TokenResult::list(vec![self.p_start(), tok.clone()]);
                } else {
                    // State 3.2: <div>
                    //            -----
                }
                let mut i = None;
                let mut prev = None;
                if self.base.backward(context, &mut i, &mut prev) {
                    if !prev.as_ref().unwrap().borrow().is_text() {
                        // State 3.1.1: ...</p>{p}<b>
                        //                        ---
                        // State 3.2.1: ...</p><div>
                        //                     -----
                        let mut list = match std::mem::replace(token, TokenResult::False) {
                            TokenResult::Arr(_, l) => l,
                            TokenResult::Obj(t) => vec![t],
                            other => {
                                *token = other;
                                return;
                            }
                        };
                        list.insert(0, token::text::make("\n\n"));
                        *token = TokenResult::list(list);
                    } else {
                        // State 3.1.2: ...</p>\n\n{p}<b>
                        //                            ---
                        // State 3.2.2: ...</p>\n\n<div>
                        //                         -----
                        // Note: PAR<ELEM> cannot occur because PAR would have been wrapped in <p> tags.
                    }
                }
            }
        } else {
            // State 2.2: <ul><li>
            //                ----
            // State 2.4: <p><b>
            //               ---
        }
    }
}
