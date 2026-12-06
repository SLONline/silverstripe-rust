//! `SilverStripe\Admin\Forms\EditorExternalLinkFormFactory` – the "Link to external URL" modal.

use std::rc::Rc;

use framework::forms::checkbox_field::CheckboxField;
use framework::forms::field_list::FieldList;
use framework::forms::form_field::rc;
use framework::forms::text_field::TextField;
use framework::forms::validation::validator::Validator;
use framework::php_serialize::PhpValue;
use framework::view::Engine;

use super::link_form_factory::{insert_link_text, require_link_text_validator, LinkContext, LinkFormFactory};
use crate::left_and_main::LeftAndMain;

/// The PHP class name of EditorExternalLinkFormFactory.
pub const CLASS: &str = "SilverStripe\\Admin\\Forms\\EditorExternalLinkFormFactory";

/// `SilverStripe\Admin\Forms\EditorExternalLinkFormFactory`: the form of the TinyMCE "Link to external URL" dialog.
pub struct EditorExternalLinkFormFactory;

impl LinkFormFactory for EditorExternalLinkFormFactory {
    fn get_form_fields(&self, _controller: &Rc<LeftAndMain>, engine: &Engine, _name: &str, context: &LinkContext) -> FieldList {
        let t = |k: &str, d: &str| Some(PhpValue::Str(engine.translate(&format!("{CLASS}.{k}"), d)));
        let fields = FieldList::new(vec![
            rc(TextField::new("Link", t("URL", "URL"), PhpValue::str("http://"), None)),
            rc(TextField::new("Description", t("LINKDESCR", "Link description"), PhpValue::str(""), None)),
            rc(TextField::new("Anchor", t("ANCHORVALUE", "Anchor"), PhpValue::str(""), None)),
            rc(CheckboxField::new("TargetBlank", t("LINKOPENNEWWIN", "Open in new window/tab"), PhpValue::Null)),
        ]);
        insert_link_text(&fields, "Link", engine.translate(&format!("{CLASS}.LINKTEXT"), "Link text"), context);
        fields
    }

    fn get_validator(&self, context: &LinkContext) -> Option<Box<dyn Validator>> {
        require_link_text_validator(context)
    }
}
