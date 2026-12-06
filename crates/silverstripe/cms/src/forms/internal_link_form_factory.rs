//! `SilverStripe\CMS\Forms\InternalLinkFormFactory` – the "Link to a page" modal.

use std::rc::Rc;

use admin::forms::link_form_factory::{insert_link_text, require_link_text_validator, LinkContext, LinkFormFactory};
use admin::left_and_main::LeftAndMain;
use framework::forms::checkbox_field::CheckboxField;
use framework::forms::field_list::FieldList;
use framework::forms::form_field::rc;
use framework::forms::text_field::TextField;
use framework::forms::tree_dropdown_field::{TreeDropdownField, TreeDropdownSource};
use framework::forms::validation::validator::Validator;
use framework::php_serialize::PhpValue;
use framework::view::Engine;

use crate::model::site_tree::CLASS as SITE_TREE;

/// The PHP class name of InternalLinkFormFactory.
pub const CLASS: &str = "SilverStripe\\CMS\\Forms\\InternalLinkFormFactory";

/// `SilverStripe\CMS\Forms\InternalLinkFormFactory`
pub struct InternalLinkFormFactory;

/// getFormFields() of InternalLinkFormFactory (AnchorLinkFormFactory calls it as parent::)
pub fn internal_link_fields(controller: &Rc<LeftAndMain>, engine: &Engine, context: &LinkContext) -> FieldList {
    let t = |k: &str, d: &str| Some(PhpValue::Str(engine.translate(&format!("{CLASS}.{k}"), d)));
    let singular = crate::controllers::cms_main::i18n_singular_name(engine, SITE_TREE);
    let source: Rc<dyn TreeDropdownSource> = Rc::new(super::cms_main_add_form::SiteTreeSource {
        env: Rc::new(crate::model::site_tree_cms_fields::AdminStore(controller.st.clone())),
        search_or_choose: engine.t("SilverStripe\\Forms\\DropdownField.SEARCH_OR_CHOOSE_MODEL", "(Search or choose {name})", &[("name", singular)]),
    });
    let mut page = TreeDropdownField::new("PageID", t("SELECT_PAGE", "Select a page"), SITE_TREE, source);
    page.title_field = "MenuTitle".into();
    page.has_empty_default = true;
    let fields = FieldList::new(vec![
        rc(page),
        rc(TextField::new("Description", t("LINKDESCR", "Link description"), PhpValue::str(""), None)),
        rc(CheckboxField::new("TargetBlank", t("LINKOPENNEWWIN", "Open in new window/tab"), PhpValue::Null)),
    ]);
    insert_link_text(&fields, "PageID", engine.translate(&format!("{CLASS}.LINKTEXT"), "Link text"), context);
    fields
}

impl LinkFormFactory for InternalLinkFormFactory {
    fn get_form_fields(&self, controller: &Rc<LeftAndMain>, engine: &Engine, _name: &str, context: &LinkContext) -> FieldList {
        internal_link_fields(controller, engine, context)
    }

    fn get_validator(&self, context: &LinkContext) -> Option<Box<dyn Validator>> {
        require_link_text_validator(context)
    }
}
