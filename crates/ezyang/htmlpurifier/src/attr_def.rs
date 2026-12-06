//! `HTMLPurifier_AttrDef`: base class for all validating attribute definitions.
//!
//! This family of classes forms the core for not only HTML attribute validation, but also any sort of
//! string that needs to be validated or cleaned (which means CSS properties and composite definitions
//! are defined here too). Besides defining (through code) what precisely makes the string valid, subclasses
//! are also responsible for cleaning the code if possible.
//!
//! PHP's `validate()` returns a string or false; here it returns `Option<String>` (None is false). The few
//! definitions that return null in PHP return `Some("")`, which every caller treats the same way.
//! Definitions are shared objects (`make()` may return `$this`, and `$required` is set on the shared
//! instance), so they live behind `Rc` with interior mutability for the flags.

pub mod clone;
pub mod css;
pub mod r#enum;
pub mod html;
pub mod integer;
pub mod lang;
pub mod switch;
pub mod text;
pub mod uri;

use std::any::Any;
use std::cell::Cell;
use std::rc::Rc;

use regex::Regex;

use crate::config::Config;
use crate::context::Context;
use crate::encoder::Encoder;
use crate::php;

/// A shared attribute definition
pub type AttrDefRef = Rc<dyn AttrDef>;

/// The properties every definition has.
#[derive(Clone, Debug, Default)]
pub struct AttrDefBase {
    /// Tells us whether or not an HTML attribute is minimized.
    pub minimized: Cell<bool>,
    /// Tells us whether or not an HTML attribute is required.
    pub required: Cell<bool>,
}

impl AttrDefBase {
    /// a definition of a minimized attribute
    pub fn minimized() -> Self {
        AttrDefBase { minimized: Cell::new(true), required: Cell::new(false) }
    }
}

/// `HTMLPurifier_AttrDef` (abstract)
pub trait AttrDef: Any {
    /// the shared properties
    fn base(&self) -> &AttrDefBase;
    /// Validates and cleans passed string according to a definition.
    fn validate(&self, string: &str, config: &Config, context: &Context) -> Option<String>;
    /// Factory method for creating this class from a string. The default returns the same object.
    fn make(&self, this: &AttrDefRef, _string: &str) -> AttrDefRef {
        this.clone()
    }
    /// `clone $def`
    fn clone_def(&self) -> AttrDefRef;
    /// for downcasting
    fn as_any(&self) -> &dyn Any;
}

/// implements the boilerplate methods of [`AttrDef`] for a `Clone` struct with a `base` field
#[macro_export]
#[doc(hidden)]
macro_rules! attr_def_common {
    () => {
        fn base(&self) -> &$crate::attr_def::AttrDefBase {
            &self.base
        }
        fn clone_def(&self) -> $crate::attr_def::AttrDefRef {
            ::std::rc::Rc::new(self.clone())
        }
        fn as_any(&self) -> &dyn ::std::any::Any {
            self
        }
    };
}

/// Convenience method that parses a string as if it were CDATA. This method process a string in the
/// manner specified at <http://www.w3.org/TR/html4/types.html#h-6.2> by removing leading and trailing
/// whitespace, ignoring line feeds, and replacing carriage returns and tabs with spaces.
pub fn parse_cdata(string: &str) -> String {
    let s = php::trim(string);
    s.replace(['\n', '\t', '\r'], " ")
}

fn rgb_regexes() -> &'static (Regex, Regex, Regex) {
    use std::sync::OnceLock;
    static R: OnceLock<(Regex, Regex, Regex)> = OnceLock::new();
    R.get_or_init(|| {
        let p = r"[\t\n\x0B\x0C\r ]*([0-9]+(\.[0-9]+)?([%]?))[\t\n\x0B\x0C\r ]*";
        (
            Regex::new(r"(rgba|hsla)\(").unwrap(),
            Regex::new(&format!(r"(rgba|hsla)\({p},{p},{p},{p}\)")).unwrap(),
            Regex::new(&format!(r"(rgb|hsl)\({p},{p},{p}\)")).unwrap(),
        )
    })
}

/// Removes spaces from rgb(0, 0, 0) so that shorthand CSS properties work properly.
pub fn munge_rgb(string: &str) -> String {
    let (has_alpha, four, three) = rgb_regexes();
    if has_alpha.is_match(string) {
        return four.replace_all(string, "${1}(${2},${5},${8},${11})").into_owned();
    }
    three.replace_all(string, "${1}(${2},${5},${8})").into_owned()
}

/// Parses a possibly escaped CSS string and returns the "pure" version of it.
pub fn expand_css_escape(string: &str) -> String {
    let b = string.as_bytes();
    let c = b.len();
    let mut ret: Vec<u8> = Vec::with_capacity(c);
    let mut i = 0;
    while i < c {
        if b[i] == b'\\' {
            i += 1;
            if i >= c {
                ret.push(b'\\');
                break;
            }
            if b[i].is_ascii_hexdigit() {
                let mut code = vec![b[i]];
                let mut a = 1;
                i += 1;
                while i < c && a < 6 {
                    if !b[i].is_ascii_hexdigit() {
                        break;
                    }
                    code.push(b[i]);
                    i += 1;
                    a += 1;
                }
                let ch = Encoder::unichr_f(php::hexdec(std::str::from_utf8(&code).unwrap_or("")));
                if Encoder::clean_utf8(&ch).is_empty() {
                    // the loop's `$i++` follows the `continue`
                    i += 1;
                    continue;
                }
                ret.extend_from_slice(ch.as_bytes());
                if i < c && !php::trim(std::str::from_utf8(&b[i..i + 1]).unwrap_or("x")).is_empty() {
                    // `$i--` then the loop's `$i++`
                } else {
                    i += 1;
                }
                continue;
            }
            if b[i] == b'\n' {
                i += 1;
                continue;
            }
        }
        ret.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&ret).into_owned()
}
