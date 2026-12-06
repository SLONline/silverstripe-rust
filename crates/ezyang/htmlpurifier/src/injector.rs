//! `HTMLPurifier_Injector`: injects tokens into the document while parsing for well-formedness. This
//! enables "formatter-like" functionality such as auto-paragraphing, smiley-ification and linkification
//! to take place.
//!
//! A note on how handlers create changes; this is done by assigning a new value to the $token reference.
//! These values can take a variety of forms and are best described HTMLPurifier_Strategy_MakeWellFormed
//! ->processToken() documentation ([`TokenResult`] here).
//!
//! PHP keeps references to the context's CurrentNesting, CurrentToken and InputZipper; the handlers here
//! receive the context and read them from it, which sees the same live values.
//!
//! Todo: Allow injectors to request a re-run on their output. This would help if an operation is
//! recursive.

pub mod auto_paragraph;
pub mod display_link_uri;
pub mod linkify;
pub mod purifier_linkify;
pub mod remove_empty;
pub mod remove_spans_without_attributes;
pub mod safe_object;

use std::cell::RefCell;
use std::rc::Rc;

use crate::config::Config;
use crate::context::Context;
use crate::html_definition::HTMLDefinition;
use crate::token::TokenRef;

/// A shared injector (the HTML definition and MakeWellFormed refer to the same object)
pub type InjectorRef = Rc<RefCell<dyn Injector>>;

/// What a handler leaves in its `$token` argument
#[derive(Clone)]
pub enum TokenResult {
    /// a token object: replaces the current token
    Obj(TokenRef),
    /// an integer: deletes that many tokens
    Int(i64),
    /// false: deletes the current token
    False,
    /// an array: tokens to splice in place of the current token, optionally led by the number of tokens
    /// to delete
    Arr(Option<i64>, Vec<TokenRef>),
}

impl TokenResult {
    /// `array($a, $b, ...)`
    pub fn list(tokens: Vec<TokenRef>) -> TokenResult {
        TokenResult::Arr(None, tokens)
    }
    /// the token, if this is still one
    pub fn token(&self) -> Option<&TokenRef> {
        match self {
            TokenResult::Obj(t) => Some(t),
            _ => None,
        }
    }
}

/// One entry of `$needed`: an element, optionally with attributes it needs
#[derive(Clone, Debug)]
pub struct Needed {
    /// the element
    pub element: String,
    /// the attributes (null when the entry is a plain element name)
    pub attributes: Option<Vec<String>>,
}

impl Needed {
    /// `array('p')`
    pub fn elements(names: &[&str]) -> Vec<Needed> {
        names.iter().map(|n| Needed { element: n.to_string(), attributes: None }).collect()
    }
    /// `array('a' => array('href'))`
    pub fn with_attrs(element: &str, attrs: &[&str]) -> Vec<Needed> {
        vec![Needed { element: element.to_string(), attributes: Some(attrs.iter().map(|s| s.to_string()).collect()) }]
    }
}

/// The properties of `HTMLPurifier_Injector`
#[derive(Clone, Default)]
pub struct InjectorBase {
    /// Advisory name of injector, this is for friendly error messages.
    pub name: String,
    /// HTMLPurifier_HTMLDefinition
    pub html_definition: Option<Rc<HTMLDefinition>>,
    /// Array of elements and attributes this injector creates and therefore need to be allowed by the
    /// definition. Takes form of array('element' => array('attr', 'attr2'), 'element2')
    pub needed: Vec<Needed>,
    /// Number of elements to rewind backwards (relative).
    pub rewind_offset: Option<i64>,
}

impl InjectorBase {
    /// a base with the given name and needed elements
    pub fn new(name: &str, needed: Vec<Needed>) -> Self {
        InjectorBase { name: name.to_string(), needed, ..Default::default() }
    }

    /// the definition prepare() stored
    pub fn def(&self) -> &HTMLDefinition {
        self.html_definition.as_ref().expect("injector prepared")
    }

    /// Rewind to a spot to re-perform processing. This is useful if you deleted a node, and now need to
    /// see if this change affected any earlier nodes. Rewinding does not affect other injectors, and can
    /// result in infinite loops if not used carefully.
    ///
    /// Warning: HTML Purifier will prevent you from fast-forwarding with this function.
    pub fn rewind_offset(&mut self, offset: i64) {
        self.rewind_offset = Some(offset);
    }

    /// Retrieves rewind offset, and then unsets it.
    pub fn get_rewind_offset(&mut self) -> Option<i64> {
        self.rewind_offset.take()
    }

    /// Prepares the injector by giving it the config and context objects: this allows references to
    /// important variables to be made within the injector. This function also checks if the HTML
    /// environment will work with the Injector (see checkNeeded()).
    ///
    /// Returns a boolean false if success, string of missing needed element/attribute if failure
    pub fn prepare(&mut self, config: &Config, _context: &Context) -> Option<String> {
        self.html_definition = Some(config.get_html_definition());
        // Even though this might fail, some unit tests ignore this and still test checkNeeded, so be
        // careful. Maybe get rid of that behavior?
        let def = self.html_definition.clone().unwrap();
        self.check_needed_def(&def)
        // currentNesting, currentToken and inputZipper are read from the context
    }

    /// This function checks if the HTML environment will work with the Injector: if p tags are not
    /// allowed, the Auto-Paragraphing injector should not be enabled.
    pub fn check_needed_def(&self, def: &HTMLDefinition) -> Option<String> {
        for needed in &self.needed {
            let element = &needed.element;
            let Some(info) = def.info.get_s(element) else {
                return Some(element.clone());
            };
            let Some(attributes) = &needed.attributes else {
                continue;
            };
            for name in attributes {
                if !info.attr.has_s(name) {
                    return Some(format!("{element}.{name}"));
                }
            }
        }
        None
    }

    /// Tests if the context node allows a certain element
    pub fn allows_element(&self, name: &str, context: &Context) -> bool {
        let def = self.def();
        let nesting = context.current_nesting.try_get();
        let nesting: Vec<TokenRef> = nesting.map(|n| n.borrow().clone()).unwrap_or_default();
        let parent = if let Some(parent_token) = nesting.last() {
            def.info.get_s(&parent_token.borrow().name)
        } else {
            def.info_parent_def.as_ref()
        };
        let Some(parent) = parent else {
            return false;
        };
        let allowed = parent.child.def().is_some_and(|c| c.elements().has_s(name));
        if !allowed || parent.excludes.has_s(name) {
            return false;
        }
        // check for exclusion
        if !nesting.is_empty() {
            let mut i = nesting.len() as i64 - 2;
            while i >= 0 {
                let node = &nesting[i as usize];
                if let Some(d) = def.info.get_s(&node.borrow().name) {
                    if d.excludes.has_s(name) {
                        return false;
                    }
                }
                i -= 1;
            }
        }
        true
    }

    /// Iterator function, which starts with the next token and continues until you reach the end of the
    /// input tokens.
    ///
    /// Warning: Please prevent previous references from interfering with this functions by setting $i =
    /// null beforehand!
    pub fn forward(&self, context: &Context, i: &mut Option<i64>, current: &mut Option<TokenRef>) -> bool {
        let zipper = context.input_zipper.get();
        let z = zipper.borrow();
        let n = match *i {
            None => z.back.len() as i64 - 1,
            Some(n) => n - 1,
        };
        *i = Some(n);
        if n < 0 {
            return false;
        }
        *current = Some(z.back[n as usize].clone());
        true
    }

    /// Similar to _forward, but accepts a third parameter $nesting (which should be initialized at 0) and
    /// stops when we hit the end tag for the node $this->inputIndex starts in.
    pub fn forward_until_end_token(
        &self,
        context: &Context,
        i: &mut Option<i64>,
        current: &mut Option<TokenRef>,
        nesting: &mut Option<i64>,
    ) -> bool {
        let result = self.forward(context, i, current);
        if !result {
            return false;
        }
        let n = nesting.get_or_insert(0);
        let c = current.as_ref().unwrap().borrow();
        if c.is_start() {
            *n += 1;
        } else if c.is_end() {
            if *n <= 0 {
                return false;
            }
            *n -= 1;
        }
        true
    }

    /// Iterator function, starts with the previous token and continues until you reach the beginning of
    /// input tokens.
    ///
    /// Warning: Please prevent previous references from interfering with this functions by setting $i =
    /// null beforehand!
    pub fn backward(&self, context: &Context, i: &mut Option<i64>, current: &mut Option<TokenRef>) -> bool {
        let zipper = context.input_zipper.get();
        let z = zipper.borrow();
        let n = match *i {
            None => z.front.len() as i64 - 1,
            Some(n) => n - 1,
        };
        *i = Some(n);
        if n < 0 {
            return false;
        }
        *current = Some(z.front[n as usize].clone());
        true
    }
}

/// `HTMLPurifier_Injector` (abstract)
pub trait Injector {
    /// the injector's properties
    fn base(&self) -> &InjectorBase;
    /// the injector's properties, mutable
    fn base_mut(&mut self) -> &mut InjectorBase;
    /// Prepares the injector (see [`InjectorBase::prepare`]); a string is the missing element or attribute.
    fn prepare(&mut self, config: &Config, context: &Context) -> Option<String> {
        self.base_mut().prepare(config, context)
    }
    /// This function checks if the HTML environment will work with the Injector (against the definition
    /// `$config->getHTMLDefinition()` returns).
    fn check_needed(&self, config: &Config) -> Option<String> {
        self.base().check_needed_def(&config.get_html_definition())
    }
    /// `checkNeeded()` against a given definition (the one being set up)
    fn check_needed_def(&self, def: &HTMLDefinition) -> Option<String> {
        self.base().check_needed_def(def)
    }
    /// Handler that is called when a text token is processed
    fn handle_text(&mut self, _token: &mut TokenResult, _config: &Config, _context: &Context) {}
    /// Handler that is called when a start or empty token is processed
    fn handle_element(&mut self, _token: &mut TokenResult, _config: &Config, _context: &Context) {}
    /// Handler that is called when an end token is processed
    fn handle_end(&mut self, token: &mut TokenResult, _config: &Config, context: &Context) {
        if let TokenResult::Obj(t) = token {
            let t = t.clone();
            self.notify_end(&t, context);
        }
    }
    /// Notifier that is called when an end token is processed
    ///
    /// Note: This differs from handlers in that the token is read-only
    fn notify_end(&mut self, _token: &TokenRef, _context: &Context) {}
}

/// `new HTMLPurifier_Injector_$name` for the injectors of the library (None for an unknown name)
pub fn create(name: &str) -> Option<InjectorRef> {
    fn r<I: Injector + 'static>(i: I) -> Option<InjectorRef> {
        Some(Rc::new(RefCell::new(i)))
    }
    match name {
        "AutoParagraph" => r(auto_paragraph::AutoParagraph::new()),
        "DisplayLinkURI" => r(display_link_uri::DisplayLinkURI::new()),
        "Linkify" => r(linkify::Linkify::new()),
        "PurifierLinkify" => r(purifier_linkify::PurifierLinkify::new()),
        "RemoveEmpty" => r(remove_empty::RemoveEmpty::new()),
        "RemoveSpansWithoutAttributes" => r(remove_spans_without_attributes::RemoveSpansWithoutAttributes::new()),
        "SafeObject" => r(safe_object::SafeObject::new()),
        _ => None,
    }
}
