//! `SilverStripe\Admin\Forms\EditorPhoneLinkFormFactory` – the "Link to phone number" modal.

use std::rc::Rc;

use framework::forms::field_list::FieldList;
use framework::forms::form_field::rc;
use framework::forms::text_field::TextField;
use framework::forms::validation::validator::Validator;
use framework::php_serialize::PhpValue;
use framework::view::Engine;

use super::link_form_factory::{insert_link_text, require_link_text_validator, LinkContext, LinkFormFactory};
use crate::left_and_main::LeftAndMain;

/// The PHP class name of EditorPhoneLinkFormFactory.
pub const CLASS: &str = "SilverStripe\\Admin\\Forms\\EditorPhoneLinkFormFactory";

/// `SilverStripe\Admin\Forms\EditorPhoneLinkFormFactory`: the form of the TinyMCE "Link to a phone number" dialog.
pub struct EditorPhoneLinkFormFactory;

impl LinkFormFactory for EditorPhoneLinkFormFactory {
    fn get_form_fields(&self, _controller: &Rc<LeftAndMain>, engine: &Engine, _name: &str, context: &LinkContext) -> FieldList {
        let t = |k: &str, d: &str| Some(PhpValue::Str(engine.translate(&format!("{CLASS}.{k}"), d)));
        let fields = FieldList::new(vec![
            rc(TextField::new("Link", t("PHONE", "Phone"), PhpValue::str(""), None)),
            rc(TextField::new("Description", t("LINKDESCR", "Link description"), PhpValue::str(""), None)),
        ]);
        insert_link_text(&fields, "Link", engine.translate(&format!("{CLASS}.LINKTEXT"), "Link text"), context);
        fields
    }

    fn get_validator(&self, context: &LinkContext) -> Option<Box<dyn Validator>> {
        require_link_text_validator(context)
    }
}
