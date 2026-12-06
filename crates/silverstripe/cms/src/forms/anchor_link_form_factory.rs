//! `SilverStripe\CMS\Forms\AnchorLinkFormFactory` – the "Anchor on a page" modal: the internal link form
//! with the current page selected and an anchor selector.

use std::rc::Rc;

use admin::forms::link_form_factory::{require_link_text_validator, LinkContext, LinkFormFactory};
use admin::left_and_main::LeftAndMain;
use framework::forms::field_list::FieldList;
use framework::forms::form_field::rc;
use framework::forms::validation::validator::Validator;
use framework::php_serialize::PhpValue;
use framework::view::Engine;

use super::anchor_selector_field::AnchorSelectorField;

/// The PHP class name of AnchorLinkFormFactory.
pub const CLASS: &str = "SilverStripe\\CMS\\Forms\\AnchorLinkFormFactory";

/// `SilverStripe\CMS\Forms\AnchorLinkFormFactory`
pub struct AnchorLinkFormFactory;

impl LinkFormFactory for AnchorLinkFormFactory {
    fn get_form_fields(&self, controller: &Rc<LeftAndMain>, engine: &Engine, _name: &str, context: &LinkContext) -> FieldList {
        let fields = super::internal_link_form_factory::internal_link_fields(controller, engine, context);
        // Ensure current page is selected
        if let Some(page_id) = fields.data_field_by_name("PageID") {
            let id = PhpValue::str(context.item_id.as_deref().unwrap_or("")).to_int();
            page_id.borrow_mut().set_value(PhpValue::Int(id));
        }
        // Get anchor selector field
        let title = engine.translate(&format!("{CLASS}.ANCHORVALUE"), "Anchor");
        fields.insert_after("PageID", rc(AnchorSelectorField::new("Anchor", Some(PhpValue::Str(title)))), true);
        fields
    }

    fn get_validator(&self, context: &LinkContext) -> Option<Box<dyn Validator>> {
        require_link_text_validator(context)
    }

    fn get_required_context(&self) -> &'static [&'static str] {
        &["RequireLinkText", "ItemID"]
    }
}
