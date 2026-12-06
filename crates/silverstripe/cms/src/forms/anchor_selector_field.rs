//! `SilverStripe\CMS\Forms\AnchorSelectorField` – a text field that suggests the anchors of the selected
//! page (action `anchors/$PageID`).

use framework::forms::form_field::{self, FormFieldTrait};
use framework::forms::text_field::{self, TextField, TEXT_FIELD};
use framework::orm::data_object::DataObject;
use framework::orm::DataStore;
use framework::php_serialize::PhpValue;
use framework::view::render::Renderer;
use framework::view::value::Value;

use crate::model::SiteTreeStore;

/// The PHP class name of AnchorSelectorField.
pub const CLASS: &str = "SilverStripe\\CMS\\Forms\\AnchorSelectorField";
const ANCESTRY: &[&str] = &[CLASS, TEXT_FIELD, form_field::FORM_FIELD];

/// `SilverStripe\CMS\Forms\AnchorSelectorField`: a text field that offers the anchors of the selected page.
#[derive(Clone)]
pub struct AnchorSelectorField {
    /// The TextField base.
    pub text_field: TextField,
}

impl AnchorSelectorField {
    /// A field with the name and title.
    pub fn new(name: &str, title: Option<PhpValue>) -> AnchorSelectorField {
        let mut text_field = TextField::parent(name, title, None);
        // TextField::__construct($name, $title, $value = '')
        text_field.form_field.value = PhpValue::str("");
        text_field.form_field.schema_component = Some("AnchorSelectorField".into());
        AnchorSelectorField { text_field }
    }

    /// anchors(): json_encode() of getAnchorsInPage((int) $PageID)
    pub fn anchors(store: &DataStore, page_id: &str) -> String {
        let id = PhpValue::str(page_id).to_int();
        framework::json::Json::List(Self::get_anchors_in_page(store, id).into_iter().map(framework::json::Json::Str).collect()).encode()
    }

    /// getAnchorsInPage(): the anchors of a page the member can view
    fn get_anchors_in_page(store: &DataStore, id: i64) -> Vec<String> {
        let Some(page) = store.page_by_id(id) else { return vec![] };
        if !store.can_view(&page) {
            return vec![];
        }
        match DataObject::get_by_id(store, crate::model::site_tree::CLASS, id) {
            Ok(Some(obj)) => crate::model::site_tree_link_tracking_parser::anchors_on_page(&obj),
            _ => vec![],
        }
    }
}

impl FormFieldTrait for AnchorSelectorField {
    framework::form_field_boilerplate!(text_field.form_field);
    framework::form_field_clone!();

    fn class_ancestry(&self) -> &'static [&'static str] {
        ANCESTRY
    }
    /// getSchemaDataDefaults(): the anchors endpoint
    fn get_schema_data_defaults(&self) -> PhpValue {
        let mut schema = text_field::get_schema_data_defaults(self, &self.text_field);
        let mut data = schema.get("data").cloned().unwrap_or_else(PhpValue::arr);
        data.set("endpoint", PhpValue::Str(form_field::link(self, Some("anchors/:id"))));
        schema.set("data", data);
        schema
    }
    fn get_schema_validation(&self) -> PhpValue {
        text_field::get_schema_validation(self, &self.text_field)
    }
    fn validator_arg(&self, method: &str) -> Option<framework::core::validation::field_validation::field_validation_trait::ValidatorArg> {
        text_field::validator_arg(&self.text_field, method)
    }
    fn get_attributes(&self) -> PhpValue {
        text_field::get_attributes(self, &self.text_field)
    }
    fn lookup(&self, name: &str, args: &[Value], r: &Renderer) -> Option<Value> {
        form_field::lookup(self, name, args, r)
    }
}

/// AnchorSelectorField `url_handlers`: 'anchors/$PageID' => 'anchors' (ModalController::register_field_action)
pub fn field_action(
    lam: &std::rc::Rc<admin::left_and_main::LeftAndMain>,
    field: &form_field::FieldRc,
    action: &str,
    params: &[&str],
    _r: &Renderer,
) -> Option<framework::control::Response> {
    if !action.eq_ignore_ascii_case("anchors") || !field.borrow().as_dyn().is_a(CLASS) {
        return None;
    }
    let body = AnchorSelectorField::anchors(&lam.st.store, params.first().copied().unwrap_or(""));
    Some(framework::control::Response { status: 200, headers: vec![("content-type", "text/html; charset=utf-8".into())], body })
}
