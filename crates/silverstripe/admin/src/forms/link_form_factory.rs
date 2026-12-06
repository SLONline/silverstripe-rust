//! `SilverStripe\Admin\Forms\LinkFormFactory` – the base of the WYSIWYG link modal forms
//! (ModalController::linkModalForm()).

use std::rc::Rc;

use framework::forms::field_list::FieldList;
use framework::forms::form::{Form, SecurityToken};
use framework::forms::form_action::FormAction;
use framework::forms::form_field::{rc, FieldRc};
use framework::forms::validation::required_fields_validator::RequiredFieldsValidator;
use framework::forms::validation::validator::Validator;
use framework::php_serialize::PhpValue;
use framework::view::Engine;

use crate::left_and_main::LeftAndMain;

/// The PHP class name of LinkFormFactory.
pub const CLASS: &str = "SilverStripe\\Admin\\Forms\\LinkFormFactory";

/// The context of getForm(): `RequireLinkText` and `ItemID`
#[derive(Clone, Debug, Default)]
pub struct LinkContext {
    /// `$context['RequireLinkText']`
    pub require_link_text: bool,
    /// `$context['ItemID']`
    pub item_id: Option<String>,
}

impl LinkContext {
    /// isset($context[$required])
    fn has(&self, key: &str) -> bool {
        match key {
            "RequireLinkText" => true,
            "ItemID" => self.item_id.is_some(),
            _ => false,
        }
    }
}

/// `SilverStripe\Admin\Forms\LinkFormFactory`: builds the forms of the editor link dialogs.
pub trait LinkFormFactory: Sync {
    /// getFormFields()
    fn get_form_fields(&self, controller: &Rc<LeftAndMain>, engine: &Engine, name: &str, context: &LinkContext) -> FieldList;

    /// getFormActions(): the primary "Insert link" button
    fn get_form_actions(&self, _controller: &Rc<LeftAndMain>, engine: &Engine, _name: &str, _context: &LinkContext) -> FieldList {
        let insert = rc(FormAction::new("insert", &engine.translate(&format!("{CLASS}.INSERT_LINK"), "Insert link")));
        insert.borrow_mut().as_dyn_mut().set_schema_data(&PhpValue::assoc(vec![("data", PhpValue::assoc(vec![("buttonStyle", PhpValue::str("primary"))]))]));
        FieldList::new(vec![insert])
    }

    /// getValidator(): none by default
    fn get_validator(&self, _context: &LinkContext) -> Option<Box<dyn Validator>> {
        None
    }

    /// getRequiredContext()
    fn get_required_context(&self) -> &'static [&'static str] {
        &["RequireLinkText"]
    }
}

/// getValidator() of the editor link forms: the link text is required when it is shown
pub fn require_link_text_validator(context: &LinkContext) -> Option<Box<dyn Validator>> {
    context.require_link_text.then(|| Box::new(RequiredFieldsValidator::new(&["Text"])) as Box<dyn Validator>)
}

/// `$fields->insertAfter('Link', TextField::create('Text', …))` when the link text is required
pub fn insert_link_text(fields: &FieldList, after: &str, title: String, context: &LinkContext) {
    if context.require_link_text {
        let text: FieldRc = rc(framework::forms::text_field::TextField::new("Text", Some(PhpValue::Str(title)), PhpValue::str(""), None));
        fields.insert_after(after, text, true);
    }
}

/// LinkFormFactory::getForm(): Err with the InvalidArgumentException message of a missing context value
pub fn get_form(factory: &dyn LinkFormFactory, controller: &Rc<LeftAndMain>, engine: &Engine, name: &str, context: &LinkContext) -> Result<Rc<Form>, String> {
    // Validate context
    for required in factory.get_required_context() {
        if !context.has(required) {
            return Err(format!("Missing required context {required}"));
        }
    }
    let fields = factory.get_form_fields(controller, engine, name, context);
    let actions = factory.get_form_actions(controller, engine, name, context);
    let validator = factory.get_validator(context);
    let token = SecurityToken { name: "SecurityID".into(), value: controller.st.security_id.clone() };
    let form = Form::new(&[], name, Some(fields), Some(actions), validator, Some(token));
    form.add_extra_class("form--no-dividers");
    Ok(form)
}
