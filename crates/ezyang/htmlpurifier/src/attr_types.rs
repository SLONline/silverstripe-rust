//! `HTMLPurifier_AttrTypes`: provides lookup array of attribute types to HTMLPurifier_AttrDef objects

use std::rc::Rc;

use crate::attr_def::clone::Clone_;
use crate::attr_def::html::bool::Bool;
use crate::attr_def::html::class::Class;
use crate::attr_def::html::color::Color;
use crate::attr_def::html::content_editable::ContentEditable;
use crate::attr_def::html::frame_target::FrameTarget;
use crate::attr_def::html::id::ID;
use crate::attr_def::html::length::Length;
use crate::attr_def::html::multi_length::MultiLength;
use crate::attr_def::html::nmtokens::Nmtokens;
use crate::attr_def::html::pixels::Pixels;
use crate::attr_def::integer::Integer;
use crate::attr_def::lang::Lang;
use crate::attr_def::r#enum::Enum;
use crate::attr_def::text::Text;
use crate::attr_def::uri::URI;
use crate::attr_def::AttrDefRef;
use crate::php::PArray;

/// `HTMLPurifier_AttrTypes`
#[derive(Clone)]
pub struct AttrTypes {
    /// Lookup array of attribute string identifiers to concrete implementations.
    info: PArray<AttrDefRef>,
}

impl Default for AttrTypes {
    fn default() -> Self {
        Self::new()
    }
}

impl AttrTypes {
    /// Constructs the info array, supplying default implementations for attribute types.
    pub fn new() -> Self {
        fn rc<T: crate::attr_def::AttrDef>(d: T) -> AttrDefRef {
            Rc::new(d)
        }
        let mut info: PArray<AttrDefRef> = PArray::new();
        // XXX This is kind of poor, since we don't actually /clone/ instances; instead, we use the
        // supplied make() attribute. So, the underlying class must know how to deal with arguments.
        // With the old implementation of Enum, that ignored its argument when handling a make dispatch,
        // the IAlign definition wouldn't work.

        // pseudo-types, must be instantiated via shorthand
        info.set("Enum", rc(Enum::new(Vec::<String>::new(), false)));
        info.set("Bool", rc(Bool::new(None)));
        info.set("CDATA", rc(Text::new()));
        info.set("ID", rc(ID::new(false)));
        info.set("Length", rc(Length::new(None)));
        info.set("MultiLength", rc(MultiLength::new(None)));
        info.set("NMTOKENS", rc(Nmtokens::new()));
        info.set("Pixels", rc(Pixels::new(None)));
        info.set("Text", rc(Text::new()));
        info.set("URI", rc(URI::new(false)));
        info.set("LanguageCode", rc(Lang::new()));
        info.set("Color", rc(Color::new()));
        info.set("IAlign", Self::make_enum("top,middle,bottom,left,right"));
        info.set("LAlign", Self::make_enum("top,bottom,left,right"));
        info.set("FrameTarget", rc(FrameTarget::new()));
        info.set("ContentEditable", rc(ContentEditable::new()));
        // unimplemented aliases
        info.set("ContentType", rc(Text::new()));
        info.set("ContentTypes", rc(Text::new()));
        info.set("Charsets", rc(Text::new()));
        info.set("Character", rc(Text::new()));
        // "proprietary" types
        info.set("Class", rc(Class::new()));
        // number is really a positive integer (one or more digits)
        // FIXME: ^^ not always, see start and value of list items
        info.set("Number", rc(Integer::new(false, false, true)));
        AttrTypes { info }
    }

    fn make_enum(input: &str) -> AttrDefRef {
        Rc::new(Clone_::new(Rc::new(Enum::new(input.split(','), false))))
    }

    /// Retrieves a type
    pub fn get(&self, type_: &str) -> AttrDefRef {
        // determine if there is any extra info tacked on
        let (type_, string) = match type_.split_once('#') {
            Some((t, s)) => (t, s),
            None => (type_, ""),
        };
        let Some(def) = self.info.get_s(type_) else {
            crate::php::throw("Exception", format!("Cannot retrieve undefined attribute type {type_}"));
        };
        def.make(def, string)
    }

    /// Sets a new implementation for a type
    pub fn set(&mut self, type_: &str, imp: AttrDefRef) {
        self.info.set(type_, imp);
    }
}
