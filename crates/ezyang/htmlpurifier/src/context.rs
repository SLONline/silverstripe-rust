//! `HTMLPurifier_Context`: registry object that contains information about the current context.
//!
//! PHP registers variables by reference under a name; here every name HTML Purifier uses is a typed slot.
//! A registered slot holds `Some`, an unregistered one `None`; the PHP errors for collisions and missing
//! names are kept.

use std::cell::RefCell;
use std::rc::Rc;

use crate::error_collector::ErrorCollector;
use crate::generator::Generator;
use crate::id_accumulator::IDAccumulator;
use crate::language::Language;
use crate::node::NodeRef;
use crate::token::TokenRef;
use crate::zipper::Zipper;

/// One registered variable of the context.
pub struct Var<T: Clone> {
    name: &'static str,
    v: RefCell<Option<T>>,
}

impl<T: Clone> Var<T> {
    const fn new(name: &'static str) -> Self {
        Var { name, v: RefCell::new(None) }
    }
    /// `register($name, $ref)`
    pub fn register(&self, value: T) {
        if self.v.borrow().is_some() {
            crate::php::throw("Exception", format!("Name {} produces collision, cannot re-register", self.name));
        }
        *self.v.borrow_mut() = Some(value);
    }
    /// `get($name)`: throws when the variable is not registered
    pub fn get(&self) -> T {
        match self.v.borrow().as_ref() {
            Some(v) => v.clone(),
            None => crate::php::throw("Exception", format!("Attempted to retrieve non-existent variable {}", self.name)),
        }
    }
    /// `get($name, true)`: None when not registered
    pub fn try_get(&self) -> Option<T> {
        self.v.borrow().clone()
    }
    /// assigns to the registered reference (`$ref = $value` on the variable the context points at)
    pub fn set(&self, value: T) {
        let mut v = self.v.borrow_mut();
        if v.is_some() {
            *v = Some(value);
        }
    }
    /// `destroy($name)`
    pub fn destroy(&self) {
        if self.v.borrow().is_none() {
            crate::php::throw("Exception", format!("Attempted to destroy non-existent variable {}", self.name));
        }
        *self.v.borrow_mut() = None;
    }
    /// `exists($name)`
    pub fn exists(&self) -> bool {
        self.v.borrow().is_some()
    }
}

/// Registry object that contains information about the current context.
pub struct Context {
    /// `Generator`
    pub generator: Var<Rc<Generator>>,
    /// `Locale`
    pub locale: Var<Rc<Language>>,
    /// `ErrorCollector`
    pub error_collector: Var<Rc<RefCell<ErrorCollector>>>,
    /// `IDAccumulator`
    pub id_accumulator: Var<Rc<RefCell<IDAccumulator>>>,
    /// `CurrentToken` (registered as false before the first token)
    pub current_token: Var<Option<TokenRef>>,
    /// `CurrentNesting`
    pub current_nesting: Var<Rc<RefCell<Vec<TokenRef>>>>,
    /// `InputZipper`
    pub input_zipper: Var<Rc<RefCell<Zipper<TokenRef>>>>,
    /// `IsInline`
    pub is_inline: Var<bool>,
    /// `CurrentNode`
    pub current_node: Var<NodeRef>,
    /// `CurrentAttr` (false before the first attribute)
    pub current_attr: Var<Option<String>>,
    /// `CurrentCSSProperty` (false before the first property)
    pub current_css_property: Var<Option<String>>,
    /// `EmbeddedURI`
    pub embedded_uri: Var<bool>,
    /// `CurrentLine` (false when line numbers are not maintained)
    pub current_line: Var<Option<i64>>,
    /// `CurrentCol`
    pub current_col: Var<Option<i64>>,
    /// `StyleBlocks` (Filter_ExtractStyleBlocks)
    pub style_blocks: Var<Rc<RefCell<Vec<String>>>>,
}

impl Default for Context {
    fn default() -> Self {
        Self::new()
    }
}

impl Context {
    /// `new HTMLPurifier_Context()`
    pub fn new() -> Self {
        Context {
            generator: Var::new("Generator"),
            locale: Var::new("Locale"),
            error_collector: Var::new("ErrorCollector"),
            id_accumulator: Var::new("IDAccumulator"),
            current_token: Var::new("CurrentToken"),
            current_nesting: Var::new("CurrentNesting"),
            input_zipper: Var::new("InputZipper"),
            is_inline: Var::new("IsInline"),
            current_node: Var::new("CurrentNode"),
            current_attr: Var::new("CurrentAttr"),
            current_css_property: Var::new("CurrentCSSProperty"),
            embedded_uri: Var::new("EmbeddedURI"),
            current_line: Var::new("CurrentLine"),
            current_col: Var::new("CurrentCol"),
            style_blocks: Var::new("StyleBlocks"),
        }
    }
    /// `$context->get('ErrorCollector', true)` when it is set (the usual `if ($e)` pattern)
    pub fn errors(&self) -> Option<Rc<RefCell<ErrorCollector>>> {
        self.error_collector.try_get()
    }
}
