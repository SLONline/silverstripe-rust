//! `HTMLPurifier_ErrorStruct`: records errors for particular segments of an HTML document such as
//! tokens, attributes or CSS properties. They can contain error structs (which apply to components of
//! what this struct is describing), but its an error to have them in the wrong order.

use std::cell::RefCell;
use std::rc::Rc;

use crate::php::{Key, PArray};
use crate::token::Token;

/// A shared error struct
pub type ErrorStructRef = Rc<RefCell<ErrorStruct>>;

/// `ErrorStruct::TOKEN`
pub const TOKEN: i64 = 0;
/// `ErrorStruct::ATTR`
pub const ATTR: i64 = 1;
/// `ErrorStruct::CSSPROP`
pub const CSSPROP: i64 = 2;

/// what an error struct describes
#[derive(Clone, Default)]
pub enum StructValue {
    /// nothing yet
    #[default]
    None,
    /// a clone of the token
    Token(Box<Token>),
    /// `array($name, 'PUT VALUE HERE')`
    Pair(String, String),
}

/// `HTMLPurifier_ErrorStruct`
#[derive(Default)]
pub struct ErrorStruct {
    /// Type of this struct.
    pub type_: Option<i64>,
    /// Value of the struct we are recording errors for. There are various values for this:
    ///  - TOKEN: Instance of HTMLPurifier_Token
    ///  - ATTR: array('attr-name', 'value')
    ///  - CSSPROP: array('prop-name', 'value')
    pub value: StructValue,
    /// Errors registered for this structure.
    pub errors: Vec<(i64, String)>,
    /// Child ErrorStructs that are from this structure. For example, a TOKEN ErrorStruct would contain
    /// ATTR ErrorStructs. This is a multi-dimensional array in form: [TYPE]['identifier']
    pub children: PArray<PArray<ErrorStructRef>>,
}

impl ErrorStruct {
    /// `getChild($type, $id)`
    pub fn get_child(&mut self, type_: i64, id: &str) -> ErrorStructRef {
        let k = Key::from_str(id);
        if self.children.get(&Key::I(type_)).is_none_or(|c| !c.has(&k)) {
            let s = Rc::new(RefCell::new(ErrorStruct { type_: Some(type_), ..Default::default() }));
            if !self.children.has(&Key::I(type_)) {
                self.children.set(Key::I(type_), PArray::new());
            }
            self.children.get_mut(&Key::I(type_)).unwrap().set(k.clone(), s);
        }
        self.children.get(&Key::I(type_)).unwrap().get(&k).unwrap().clone()
    }

    /// `addError($severity, $message)`
    pub fn add_error(&mut self, severity: i64, message: &str) {
        self.errors.push((severity, message.to_string()));
    }
}
