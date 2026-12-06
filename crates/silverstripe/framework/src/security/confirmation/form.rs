//! SilverStripe\Security\Confirmation\Form – lists the items of a Storage and asks to confirm or refuse them

use std::rc::Rc;

use super::storage::Storage;
use crate::forms::field_group::FieldGroup;
use crate::forms::field_list::FieldList;
use crate::forms::form::{Form as BaseForm, SecurityToken, FORM};
use crate::forms::form_action::FormAction;
use crate::forms::form_field::{rc, FieldRc};
use crate::forms::header_field::HeaderField;
use crate::forms::hidden_field::HiddenField;
use crate::forms::label_field::LabelField;
use crate::php_serialize::PhpValue;
use crate::view::i18n::Translator;

/// PHP class name `SilverStripe\Security\Confirmation\Form`.
pub const CONFIRMATION_FORM: &str = "SilverStripe\\Security\\Confirmation\\Form";
const CLASSES: &[&str] = &[CONFIRMATION_FORM, FORM];

/// `Confirmation\Form`: the form listing the confirmation items of a storage.
pub struct Form {
    /// The underlying framework form.
    pub form: Rc<BaseForm>,
}

/// the confirmation form could not be built or submitted (ValidationException)
pub struct ValidationException(pub String);

impl Form {
    /// Form::__construct($storageId, $controller, $formConstructor); `token` is SecurityToken::inst(),
    /// `cookie` the request's cookie of Storage::getCookieKey() (the stored POST data)
    pub fn new(
        storage: &mut Storage,
        name: &str,
        t: &Translator,
        token: SecurityToken,
        cookie: impl Fn(&str) -> Option<String>,
    ) -> Result<Form, ValidationException> {
        let (fields, actions) = if !storage.get_items().is_empty() {
            (Self::build_field_list(storage, &cookie)?, Some(Self::build_action_list(storage, t)))
        } else {
            (Self::build_empty_field_list(t), None)
        };
        let form = BaseForm::new(CLASSES, name, Some(fields), actions, None, None);
        form.restore_form_state(storage.session());
        // the token is always on: Form::__construct() enables it, and so does this form unless the
        // original request was a POST
        form.enable_security_token(token);
        Ok(Form { form })
    }

    /// Form::buildActionList()
    fn build_action_list(storage: &mut Storage, t: &Translator) -> FieldList {
        let cancel = FormAction::new("doRefuse", &t.t(&format!("{CONFIRMATION_FORM}.REFUSE"), "Cancel", &[]));
        let mut confirm = FormAction::new("doConfirm", &t.t(&format!("{CONFIRMATION_FORM}.CONFIRM"), "Run the action", &[]));
        confirm.form_field.autofocus = true;
        if storage.get_http_method().as_deref() == Some("POST") {
            let url = storage.get_success_url().unwrap_or_default();
            confirm.form_field.set_attribute("formaction", PhpValue::Str(crate::view::dbfield::raw2xml(&url)));
        }
        FieldList::new(vec![rc(cancel), rc(confirm)])
    }

    /// Form::buildFieldList(): a group with the name and description of each item, the hashed items
    /// and, for a POST, the CSRF token and the original POST data
    fn build_field_list(storage: &mut Storage, cookie: &dyn Fn(&str) -> Option<String>) -> Result<FieldList, ValidationException> {
        let mut fields: Vec<FieldRc> = vec![];
        for item in storage.get_items() {
            let mut group: Vec<FieldRc> = vec![rc(HeaderField::new("", Some(PhpValue::str(item.get_name())), 2))];
            if !item.get_description().is_empty() {
                group.push(rc(LabelField::new(item.get_description(), None)));
            }
            fields.push(rc(FieldGroup::new(None, group)));
        }
        for (key, val) in storage.get_hashed_items() {
            fields.push(rc(HiddenField::new(&key, None, PhpValue::Str(val))));
        }
        if storage.get_http_method().as_deref() == Some("POST") {
            fields.push(rc(HiddenField::new(&storage.get_csrf_token(), None, PhpValue::str("1"))));
            let key = storage.get_cookie_key();
            let Some(data) = storage.get_success_post_vars(cookie(&key).as_deref()) else {
                return Err(ValidationException("Sorry, your cookies seem to have expired. Try to repeat the initial action.".into()));
            };
            for (k, v) in data {
                fields.push(rc(HiddenField::new(&k, None, PhpValue::Str(v))));
            }
        }
        Ok(FieldList::new(fields))
    }

    /// Form::buildEmptyFieldList()
    fn build_empty_field_list(t: &Translator) -> FieldList {
        FieldList::new(vec![rc(HeaderField::new("", Some(PhpValue::Str(t.t(&format!("{CONFIRMATION_FORM}.EMPTY_TITLE"), "Nothing to confirm", &[]))), 2))])
    }

    /// Form::doRefuse(): the failure URL, after the storage is cleaned up
    pub fn do_refuse(storage: &mut Storage) -> String {
        let url = storage.get_failure_url().unwrap_or_default();
        storage.cleanup();
        url
    }

    /// Form::doConfirm(): the success URL once the submitted data confirms every item
    pub fn do_confirm(storage: &mut Storage, data: &PhpValue) -> Result<String, ValidationException> {
        if !storage.confirm(data) {
            return Err(ValidationException("Sorry, we could not verify the parameters".into()));
        }
        Ok(storage.get_success_url().unwrap_or_default())
    }
}
