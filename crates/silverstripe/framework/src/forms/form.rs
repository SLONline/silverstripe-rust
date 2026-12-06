//! `SilverStripe\Forms\Form` – a form with its fields, actions, validator and message.
//!
//! A Form is shared like the PHP object (`Rc<Form>`, fields hold a `Weak<Form>`); its mutable state lives in
//! cells. The controller is reduced to its link (`set_controller_link`, used by FormAction()), the session is
//! passed to the session state methods (Form::getSession() = the request session). Not ported: saveInto() and
//! loading from a record object.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};

use super::field_list::FieldList;
use super::form_field::{self, FieldRc};
use super::form_message::FormMessage;
use super::form_template_helper::FormTemplateHelper;
use super::hidden_field::HiddenField;
use super::validation::validator::Validator;
use super::validation::ValidationResult;
use crate::control::session::Session;
use crate::php_serialize::PhpValue;
use crate::view::i18n::Translator;
use crate::view::render::Renderer;
use crate::view::value::{Value, ViewData};

/// `Form::class`.
pub const FORM: &str = "SilverStripe\\Forms\\Form";
/// `Form::DEFAULT_NAME`.
pub const DEFAULT_NAME: &str = "Form";
/// `Form::ENC_TYPE_URLENCODED`.
pub const ENC_TYPE_URLENCODED: &str = "application/x-www-form-urlencoded";
/// `Form::ENC_TYPE_MULTIPART` (used when the form has a FileField).
pub const ENC_TYPE_MULTIPART: &str = "multipart/form-data";

/// `Form::MERGE_DEFAULT`: loadDataFrom() merge mode flags, none set.
pub const MERGE_DEFAULT: i64 = 0b0000;
/// `Form::MERGE_CLEAR_MISSING`: clear fields that are missing in the data.
pub const MERGE_CLEAR_MISSING: i64 = 0b0001;
/// `Form::MERGE_IGNORE_FALSEISH`: ignore false-ish values in the data.
pub const MERGE_IGNORE_FALSEISH: i64 = 0b0010;
/// `Form::MERGE_AS_INTERNAL_VALUE`: load the data with setValue() (internal values).
pub const MERGE_AS_INTERNAL_VALUE: i64 = 0b0100;
/// `Form::MERGE_AS_SUBMITTED_VALUE`: load the data with setSubmittedValue() (submitted values).
pub const MERGE_AS_SUBMITTED_VALUE: i64 = 0b1000;

/// SecurityToken (name and value of the CSRF token field); None = NullSecurityToken
#[derive(Clone, Debug)]
pub struct SecurityToken {
    /// The token field name (`SecurityID`).
    pub name: String,
    /// The token value of the session.
    pub value: String,
}

impl SecurityToken {
    /// SecurityToken::updateFieldSet()
    pub fn update_field_set(&self, fields: &FieldList) -> Option<FieldRc> {
        if fields.field_by_name(&self.name).is_some() {
            return None;
        }
        let field = form_field::rc(HiddenField::new(&self.name, None, PhpValue::str(self.value.as_str())));
        fields.push(field.clone());
        Some(field)
    }
}

/// Form::setValidationResponseCallback(): a custom response for a failed validation (None = default handling)
pub type ValidationResponseCallback = Rc<dyn Fn(&ValidationResult) -> Option<crate::control::Response>>;

/// `SilverStripe\Forms\Form`: a form with its fields, actions, validator and message (shared as `Rc<Form>`).
pub struct Form {
    self_ref: Weak<Form>,
    /// class ancestry, most specific first (template candidates, short class name)
    pub classes: Vec<&'static str>,
    /// `$IncludeFormTag`: render the `<form>` tag around the fields.
    pub include_form_tag: Cell<bool>,
    name: RefCell<String>,
    fields: RefCell<FieldList>,
    actions: RefCell<FieldList>,
    validator: RefCell<Option<Box<dyn Validator>>>,
    form_method: RefCell<String>,
    strict_form_method_check: Cell<bool>,
    target: RefCell<Option<String>>,
    legend: RefCell<Option<String>>,
    template: RefCell<Option<String>>,
    security_token: RefCell<Option<SecurityToken>>,
    extra_classes: RefCell<Vec<String>>,
    enc_type: RefCell<Option<String>>,
    attributes: RefCell<PhpValue>,
    html_id: RefCell<Option<String>>,
    form_action_path: RefCell<Option<String>>,
    /// LeftAndMainFormRequestHandler::$extra: URL segments its Link() adds after the form name
    request_handler_extra: RefCell<Vec<String>>,
    notify_unsaved_changes: Cell<bool>,
    has_default_action: Cell<bool>,
    redirect_to_form_on_validation_error: Cell<bool>,
    /// Form::$validationExemptActions
    validation_exempt_actions: RefCell<Vec<String>>,
    /// Form::$validationResponseCallback
    validation_response_callback: RefCell<Option<ValidationResponseCallback>>,
    /// `$this->getRequestHandler()->buttonClicked()`: the action name the request handler set
    button_clicked_func: RefCell<Option<String>>,
    /// `$this->getController()->Link()` (None = no controller)
    controller_link: RefCell<Option<String>>,
    /// `$this->getController()` as template scope (`$Controller`)
    controller: RefCell<Option<Value>>,
    /// setTemplate() with an array of candidates
    templates: RefCell<Vec<(String, Option<&'static str>)>>,
    /// The form message (FormMessage trait state).
    pub message: RefCell<FormMessage>,
    /// dynamic properties (`$form->Backlink = …`, ModelData::setDynamicData())
    dynamic_data: RefCell<Vec<(String, Value)>>,
    form_requires_sudo_mode: Cell<bool>,
    /// `$this->record`: the record loadDataFrom() was given (getRecord())
    record: RefCell<Option<crate::orm::data_object::DataObject>>,
}

impl Form {
    /// Form::__construct($controller, $name, $fields, $actions, $validator). `security_token` is the token of the
    /// current session when SecurityToken is enabled (None = NullSecurityToken).
    pub fn new(
        classes: &[&'static str],
        name: &str,
        fields: Option<FieldList>,
        actions: Option<FieldList>,
        validator: Option<Box<dyn Validator>>,
        security_token: Option<SecurityToken>,
    ) -> Rc<Form> {
        let fields = fields.unwrap_or_else(|| FieldList::new(vec![]));
        let actions = actions.unwrap_or_else(|| FieldList::new(vec![]));
        let mut classes = classes.to_vec();
        if classes.last() != Some(&FORM) {
            classes.push(FORM);
        }
        let form = Rc::new_cyclic(|w| Form {
            self_ref: w.clone(),
            classes,
            include_form_tag: Cell::new(true),
            name: RefCell::new(name.into()),
            fields: RefCell::new(fields.clone()),
            actions: RefCell::new(actions.clone()),
            validator: RefCell::new(validator),
            form_method: RefCell::new("POST".into()),
            strict_form_method_check: Cell::new(true),
            target: RefCell::new(None),
            legend: RefCell::new(None),
            template: RefCell::new(None),
            security_token: RefCell::new(security_token),
            extra_classes: RefCell::new(vec![]),
            enc_type: RefCell::new(None),
            attributes: RefCell::new(PhpValue::arr()),
            html_id: RefCell::new(None),
            form_action_path: RefCell::new(None),
            request_handler_extra: RefCell::new(vec![]),
            notify_unsaved_changes: Cell::new(false),
            has_default_action: Cell::new(true),
            redirect_to_form_on_validation_error: Cell::new(false),
            validation_exempt_actions: RefCell::new(vec![]),
            validation_response_callback: RefCell::new(None),
            button_clicked_func: RefCell::new(None),
            controller_link: RefCell::new(None),
            controller: RefCell::new(None),
            templates: RefCell::new(vec![]),
            message: RefCell::new(FormMessage::default()),
            dynamic_data: RefCell::new(vec![]),
            form_requires_sudo_mode: Cell::new(false),
            record: RefCell::new(None),
        });
        fields.set_form(&form);
        actions.set_form(&form);
        form
    }

    fn this(&self) -> Rc<Form> {
        self.self_ref.upgrade().expect("form dropped")
    }

    /// ClassInfo::shortName(static::class)
    pub fn short_class_name(&self) -> String {
        self.classes[0].rsplit('\\').next().unwrap_or("").to_string()
    }

    /// `Form::getName()`.
    pub fn get_name(&self) -> String {
        self.name.borrow().clone()
    }
    /// `Form::setName()`.
    pub fn set_name(&self, name: &str) {
        *self.name.borrow_mut() = name.into();
    }
    /// `Form::getHTMLID()`: the custom HTML id (None = generated by FormTemplateHelper).
    pub fn get_html_id(&self) -> Option<String> {
        self.html_id.borrow().clone()
    }
    /// `Form::setHTMLID()`.
    pub fn set_html_id(&self, id: &str) {
        *self.html_id.borrow_mut() = Some(id.into());
    }

    /// `Form::getNotifyUnsavedChanges()`.
    pub fn get_notify_unsaved_changes(&self) -> bool {
        self.notify_unsaved_changes.get()
    }
    /// `Form::setNotifyUnsavedChanges()`.
    pub fn set_notify_unsaved_changes(&self, flag: bool) {
        self.notify_unsaved_changes.set(flag);
    }

    // ---- validator ----

    /// `Form::getValidator()`.
    pub fn get_validator(&self) -> std::cell::Ref<'_, Option<Box<dyn Validator>>> {
        self.validator.borrow()
    }
    /// Form::setValidator()
    pub fn set_validator(&self, validator: Option<Box<dyn Validator>>) {
        if validator.is_some() {
            *self.validator.borrow_mut() = validator;
        }
    }
    /// `Form::unsetValidator()`.
    pub fn unset_validator(&self) {
        *self.validator.borrow_mut() = None;
    }

    /// FormField::Required(): `$form->getValidator()->fieldIsRequired($name)`
    pub fn field_is_required(&self, name: &str) -> bool {
        match self.validator.try_borrow() {
            Ok(v) => v.as_ref().is_some_and(|v| v.field_is_required(name)),
            Err(_) => false,
        }
    }

    // ---- fields ----

    /// Form::getExtraFields()
    pub fn get_extra_fields(&self) -> FieldList {
        let extra = FieldList::new(vec![]);
        let token = self.security_token.borrow().clone();
        if let Some(token) = token {
            let fields = self.fields.borrow().clone();
            if let Some(f) = token.update_field_set(&fields) {
                f.borrow_mut().set_form(Some(self.self_ref.clone()));
            }
        }
        if self.form_method().to_uppercase() != self.form_http_method() {
            let f = form_field::rc(HiddenField::new("_method", Some(PhpValue::str("")), PhpValue::str(self.form_http_method())));
            f.borrow_mut().set_form(Some(self.self_ref.clone()));
            extra.push(f);
        }
        extra
    }

    /// Form::saveInto($record): each saveable field (ClassName last, ID never) saves its data value
    /// (the `save{$Name}()` record methods are not ported: no ported class declares one)
    pub fn save_into(&self, ds: &crate::orm::DataStore, record: &mut crate::orm::data_object::DataObject) -> Result<(), crate::orm::data_object::OrmError> {
        record.invoke_with_extensions(ds, "onBeforeFormSaveInto")?;
        let mut last = None;
        for (name, field) in self.fields().saveable_fields() {
            if name == "ClassName" {
                last = Some(field);
            } else if name != "ID" {
                field.borrow().save_into(ds, record)?;
            }
        }
        if let Some(f) = last {
            f.borrow().save_into(ds, record)?;
        }
        record.invoke_with_extensions(ds, "onAfterFormSaveInto")
    }

    /// Form::Fields()
    pub fn fields(&self) -> FieldList {
        let fields = self.fields.borrow().clone();
        for field in self.get_extra_fields().items() {
            let name = field.borrow().get_name();
            if fields.field_by_name(&name).is_none() {
                fields.push(field);
            }
        }
        fields
    }

    /// Form::HiddenFields()
    pub fn hidden_fields(&self) -> FieldList {
        self.fields().hidden_fields()
    }

    /// Form::VisibleFields()
    pub fn visible_fields(&self) -> FieldList {
        self.fields().visible_fields()
    }

    /// Form::setFields()
    pub fn set_fields(&self, fields: FieldList) {
        fields.set_form(&self.this());
        *self.fields.borrow_mut() = fields;
    }

    /// Form::transform($trans): fields and actions are replaced by their transformed versions and validation is
    /// removed
    pub fn transform(&self, trans: fn(&FieldRc) -> FieldRc) {
        let fields = self.fields.borrow().clone();
        *self.fields.borrow_mut() = FieldList::new(fields.items().iter().map(trans).collect());
        let actions = self.actions.borrow().clone();
        *self.actions.borrow_mut() = FieldList::new(actions.items().iter().map(trans).collect());
        if let Some(v) = self.validator.borrow_mut().as_mut() {
            v.remove_validation();
        }
    }

    /// Form::makeReadonly()
    pub fn make_readonly(&self) {
        self.transform(super::form_field::transform_readonly);
    }

    /// Form::requireSudoMode(). `admin_context`: the controller is an AdminController or a
    /// GridFieldDetailForm_ItemRequest; `sudo_mode_active`: SudoModeServiceInterface::check() of the session.
    pub fn require_sudo_mode(&self, admin_context: bool, sudo_mode_active: bool) {
        // Check that the current request handler for the form is one that's used
        // in an admin context where sudo mode makes sense
        if !admin_context {
            return;
        }
        // Check if sudo mode is currently enabled
        if sudo_mode_active {
            return;
        }
        // If sudo mode is not active, make the form readonly and add a sudo mode password field
        // assuming that wasn't already there
        self.make_readonly();
        let fields = self.fields();
        let has_sudo_mode_field = fields.items().iter().any(|f| f.borrow().is_a(super::sudo_mode_password_field::SUDO_MODE_PASSWORD_FIELD));
        if !has_sudo_mode_field {
            let field = form_field::rc(super::sudo_mode_password_field::SudoModePasswordField::new());
            // Manually call setForm() to the field as the field list is being updated after the
            // form is created, which is when setForm() is normally being created
            field.borrow_mut().set_form(Some(self.self_ref.clone()));
            fields.unshift(field);
        }
        self.form_requires_sudo_mode.set(true);
    }

    /// Form::getFormRequiresSudoMode()
    pub fn get_form_requires_sudo_mode(&self) -> bool {
        self.form_requires_sudo_mode.get()
    }

    /// Form::Actions()
    pub fn actions(&self) -> FieldList {
        self.actions.borrow().clone()
    }

    /// Form::setActions()
    pub fn set_actions(&self, actions: FieldList) {
        actions.set_form(&self.this());
        *self.actions.borrow_mut() = actions;
    }

    /// Form::unsetAllActions()
    pub fn unset_all_actions(&self) {
        *self.actions.borrow_mut() = FieldList::new(vec![]);
    }

    /// Form::defaultAction()
    pub fn default_action(&self) -> Option<FieldRc> {
        if !self.has_default_action.get() {
            return None;
        }
        self.actions().flatten_fields().items().into_iter().find(|f| f.borrow().as_dyn().is_a(super::form_action::FORM_ACTION))
    }

    /// `Form::disableDefaultAction()`.
    pub fn disable_default_action(&self) {
        self.has_default_action.set(false);
    }

    // ---- security token ----

    /// `Form::disableSecurityToken()` (PHP: sets a NullSecurityToken).
    pub fn disable_security_token(&self) {
        *self.security_token.borrow_mut() = None;
    }
    /// `Form::enableSecurityToken()` with the session's token.
    pub fn enable_security_token(&self, token: SecurityToken) {
        *self.security_token.borrow_mut() = Some(token);
    }
    /// `Form::getSecurityToken()` (None = NullSecurityToken).
    pub fn get_security_token(&self) -> Option<SecurityToken> {
        self.security_token.borrow().clone()
    }

    // ---- attributes ----

    /// Form::getDefaultAttributes()
    pub fn get_default_attributes(&self) -> PhpValue {
        let mut class = self.extra_class();
        let has_errors = self.validator.borrow().as_ref().is_some_and(|v| !v.base().result.messages.is_empty());
        if has_errors {
            class.push_str(" validationerror");
        }
        PhpValue::assoc(vec![
            ("id", PhpValue::Str(self.form_name())),
            ("action", PhpValue::Str(self.form_action())),
            ("method", PhpValue::Str(self.form_method())),
            ("enctype", PhpValue::Str(self.get_enc_type())),
            ("target", self.target.borrow().clone().into()),
            ("class", PhpValue::Str(class)),
        ])
    }

    /// AttributesHTML::getAttributes()
    pub fn get_attributes(&self) -> PhpValue {
        self.get_default_attributes().merge(&self.attributes.borrow())
    }

    /// `AttributesHTML::setAttribute()`.
    pub fn set_attribute(&self, name: &str, value: impl Into<PhpValue>) {
        self.attributes.borrow_mut().set(name, value.into());
    }

    /// `AttributesHTML::getAttribute()`: Null when unset or null.
    pub fn get_attribute(&self, name: &str) -> PhpValue {
        match self.get_attributes().get(name) {
            Some(v) if !v.is_null() => v.clone(),
            _ => PhpValue::Null,
        }
    }

    /// AttributesHTML::getAttributesHTML(...$exclude) / Form::FormAttributes()
    pub fn get_attributes_html(&self, exclude: &[String]) -> String {
        form_field::attributes_html(&self.get_attributes(), exclude)
    }

    /// `Form::setTarget()`.
    pub fn set_target(&self, target: &str) {
        *self.target.borrow_mut() = Some(target.into());
    }
    /// `Form::setLegend()`.
    pub fn set_legend(&self, legend: &str) {
        *self.legend.borrow_mut() = Some(legend.into());
    }
    /// `Form::getLegend()`.
    pub fn get_legend(&self) -> Option<String> {
        self.legend.borrow().clone()
    }
    /// `Form::setTemplate()` with one template name.
    pub fn set_template(&self, template: &str) {
        *self.template.borrow_mut() = Some(template.into());
    }
    /// `Form::getTemplate()`.
    pub fn get_template(&self) -> Option<String> {
        self.template.borrow().clone()
    }
    /// Form::setTemplate() with an array of candidates
    pub fn set_templates(&self, templates: Vec<(String, Option<&'static str>)>) {
        *self.templates.borrow_mut() = templates;
    }

    /// Form::getTemplates(): SSViewer::get_templates_by_class(static::class, '', Form::class)
    pub fn get_templates(&self) -> Vec<(String, Option<&'static str>)> {
        let mut t = self.templates.borrow().clone();
        if let Some(c) = self.get_template() {
            t.push((c, None));
        }
        for class in &self.classes {
            t.push((class.to_string(), None));
            t.push((class.to_string(), Some("Includes")));
        }
        t
    }

    /// Form::getEncType()
    pub fn get_enc_type(&self) -> String {
        if let Some(e) = self.enc_type.borrow().as_ref().filter(|e| !e.is_empty()) {
            return e.clone();
        }
        let fields = self.fields.borrow().clone();
        if fields.get_data_fields(true).iter().any(|(_, f)| f.borrow().as_dyn().is_a("SilverStripe\\Forms\\FileField")) {
            return ENC_TYPE_MULTIPART.into();
        }
        ENC_TYPE_URLENCODED.into()
    }
    /// `Form::setEncType()`.
    pub fn set_enc_type(&self, enc_type: &str) {
        *self.enc_type.borrow_mut() = Some(enc_type.into());
    }

    /// Form::FormHttpMethod()
    pub fn form_http_method(&self) -> String {
        self.form_method.borrow().clone()
    }

    /// Form::FormMethod()
    pub fn form_method(&self) -> String {
        let m = self.form_method.borrow();
        if *m == "GET" || *m == "POST" {
            m.clone()
        } else {
            "POST".into()
        }
    }

    /// Form::setFormMethod()
    pub fn set_form_method(&self, method: &str, strict: Option<bool>) {
        *self.form_method.borrow_mut() = method.to_uppercase();
        if let Some(s) = strict {
            self.strict_form_method_check.set(s);
        }
    }
    /// Form::setStrictFormMethodCheck()
    pub fn set_strict_form_method_check(&self, s: bool) {
        self.strict_form_method_check.set(s);
    }
    /// `Form::getStrictFormMethodCheck()`.
    pub fn get_strict_form_method_check(&self) -> bool {
        self.strict_form_method_check.get()
    }

    /// Form::FormAction(): the custom path or FormRequestHandler::Link() (null without a controller: '')
    pub fn form_action(&self) -> String {
        if let Some(p) = self.form_action_path.borrow().clone().filter(|p| !p.is_empty()) {
            return p;
        }
        super::form_request_handler::FormRequestHandler::link_for(self, None).unwrap_or_default()
    }

    /// Form::setController(): only the controller link is kept
    pub fn set_controller_link(&self, link: Option<&str>) {
        *self.controller_link.borrow_mut() = link.map(str::to_string);
    }
    /// The link of the form's controller (`getController()->Link()`; None = no controller).
    pub fn get_controller_link(&self) -> Option<String> {
        self.controller_link.borrow().clone()
    }
    /// `$form->$name = $value` (ModelData::setDynamicData())
    pub fn set_dynamic_data(&self, name: &str, value: Value) {
        let mut d = self.dynamic_data.borrow_mut();
        match d.iter_mut().find(|(k, _)| k.eq_ignore_ascii_case(name)) {
            Some(e) => e.1 = value,
            None => d.push((name.to_string(), value)),
        }
    }

    /// A dynamic property set with `set_dynamic_data()` (name compared case-insensitively).
    pub fn get_dynamic_data(&self, name: &str) -> Option<Value> {
        self.dynamic_data.borrow().iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.clone())
    }

    /// Form::setController(): the controller as template scope
    pub fn set_controller_value(&self, controller: Value) {
        *self.controller.borrow_mut() = Some(controller);
    }
    /// `Form::getController()` as template scope.
    pub fn get_controller_value(&self) -> Option<Value> {
        self.controller.borrow().clone()
    }

    /// Form::setValidationExemptActions()
    pub fn set_validation_exempt_actions(&self, actions: &[&str]) {
        *self.validation_exempt_actions.borrow_mut() = actions.iter().map(|a| a.to_string()).collect();
    }
    /// `Form::getValidationExemptActions()`.
    pub fn get_validation_exempt_actions(&self) -> Vec<String> {
        self.validation_exempt_actions.borrow().clone()
    }

    /// Form::actionIsValidationExempt()
    pub fn action_is_validation_exempt(&self, action: Option<&FieldRc>) -> bool {
        // Non-actions don't bypass validation
        let Some(action) = action else { return false };
        let a = action.borrow();
        let Some(fa) = a.as_dyn().downcast_ref::<super::form_action::FormAction>() else { return false };
        if fa.validation_exempt {
            return true;
        }
        self.validation_exempt_actions.borrow().contains(&fa.action_name())
    }

    /// Form::setValidationResponseCallback()
    pub fn set_validation_response_callback(&self, callback: Option<ValidationResponseCallback>) {
        *self.validation_response_callback.borrow_mut() = callback;
    }
    /// `Form::getValidationResponseCallback()`.
    pub fn get_validation_response_callback(&self) -> Option<ValidationResponseCallback> {
        self.validation_response_callback.borrow().clone()
    }

    /// FormRequestHandler::setButtonClicked() on the form's request handler
    pub fn set_button_clicked_func(&self, func_name: Option<&str>) {
        *self.button_clicked_func.borrow_mut() = func_name.map(str::to_string);
    }
    /// The action name the request handler set as clicked (see `set_button_clicked_func()`).
    pub fn get_button_clicked_func(&self) -> Option<String> {
        self.button_clicked_func.borrow().clone()
    }

    /// FormRequestHandler::buttonClicked(): the FormAction of the clicked action among the fields and actions
    pub fn button_clicked(&self) -> Option<FieldRc> {
        let clicked = self.get_button_clicked_func()?;
        self.get_all_actions().into_iter().find(|a| {
            a.borrow().as_dyn().downcast_ref::<super::form_action::FormAction>().is_some_and(|a| a.action_name() == clicked)
        })
    }

    /// FormRequestHandler::getAllActions(): the FormAction instances among the fields and actions
    pub fn get_all_actions(&self) -> Vec<FieldRc> {
        // array_merge() of the data fields and actions by name
        let mut all = self.fields().get_data_fields(true);
        for (name, action) in self.actions().get_data_fields(true) {
            match all.iter_mut().find(|(n, _)| *n == name) {
                Some(e) => e.1 = action,
                None => all.push((name, action)),
            }
        }
        all.into_iter().map(|(_, f)| f).filter(|f| f.borrow().as_dyn().is_a(super::form_action::FORM_ACTION)).collect()
    }

    /// `Form::getRedirectToFormOnValidationError()`.
    pub fn get_redirect_to_form_on_validation_error(&self) -> bool {
        self.redirect_to_form_on_validation_error.get()
    }
    /// Form::setRedirectToFormOnValidationError()
    pub fn set_redirect_to_form_on_validation_error(&self, flag: bool) {
        self.redirect_to_form_on_validation_error.set(flag);
    }
    /// Form::setRequestHandler(LeftAndMainFormRequestHandler::create($form, $extra))
    pub fn set_request_handler_extra(&self, extra: Vec<String>) {
        *self.request_handler_extra.borrow_mut() = extra;
    }
    /// The extra URL segments of a LeftAndMainFormRequestHandler (see `set_request_handler_extra()`).
    pub fn get_request_handler_extra(&self) -> Vec<String> {
        self.request_handler_extra.borrow().clone()
    }
    /// `Form::setFormAction()`: a custom action URL instead of the request handler's link.
    pub fn set_form_action(&self, path: &str) {
        *self.form_action_path.borrow_mut() = Some(path.into());
    }

    /// Form::FormName()
    pub fn form_name(&self) -> String {
        FormTemplateHelper::generate_form_id(self)
    }

    /// Form::extraClass()
    pub fn extra_class(&self) -> String {
        self.extra_classes.borrow().join(" ")
    }
    /// `Form::hasExtraClass()`: whether all the given classes are set.
    pub fn has_extra_class(&self, class: &str) -> bool {
        let classes = self.extra_classes.borrow();
        form_field::split_ws(class).iter().all(|c| classes.contains(c))
    }
    /// `Form::addExtraClass()`: one or more space separated classes.
    pub fn add_extra_class(&self, class: &str) {
        let mut classes = self.extra_classes.borrow_mut();
        for c in form_field::split_ws(class) {
            if !classes.contains(&c) {
                classes.push(c);
            }
        }
    }
    /// `Form::removeExtraClass()`: one or more space separated classes.
    pub fn remove_extra_class(&self, class: &str) {
        let remove = form_field::split_ws(class);
        self.extra_classes.borrow_mut().retain(|c| !remove.contains(c));
    }

    // ---- messages ----

    /// FormMessage::setMessage()
    pub fn set_message(&self, message: &str, ty: &str, cast: &str) {
        self.message.borrow_mut().set_message(message, ty, cast);
    }

    /// FormMessage::appendMessage()
    pub fn append_message(&self, message: &str, ty: &str, cast: &str, force: bool) {
        self.message.borrow_mut().append_message(message, ty, cast, force);
    }

    /// Form::clearMessage() without the session: FormMessage::clearMessage(); see `clear_message_and_state`
    pub fn clear_message(&self) {
        self.message.borrow_mut().clear();
    }

    /// Form::clearMessage(): message and form state
    pub fn clear_message_and_state(&self, session: &mut Session) {
        self.clear_message();
        self.clear_form_state(session);
    }

    // ---- session state ----

    fn session_key(&self, part: &str) -> String {
        format!("FormInfo.{}.{part}", self.form_name())
    }

    /// Form::restoreFormState()
    pub fn restore_form_state(&self, session: &Session) {
        if let Some(result) = self.get_session_validation_result(session) {
            self.load_messages_from(&result);
        }
        if let Some(data) = self.get_session_data(session) {
            self.load_data_from(&data, MERGE_AS_INTERNAL_VALUE, &[]);
        }
    }

    /// Form::clearFormState()
    pub fn clear_form_state(&self, session: &mut Session) {
        session.clear(&self.session_key("result"));
        session.clear(&self.session_key("data"));
    }

    /// Form::getSessionData()
    pub fn get_session_data(&self, session: &Session) -> Option<PhpValue> {
        session.get(&self.session_key("data")).filter(|v| !v.is_null()).cloned()
    }

    /// Form::setSessionData()
    pub fn set_session_data(&self, session: &mut Session, data: PhpValue) {
        session.set(&self.session_key("data"), data);
    }

    /// Form::getSessionValidationResult()
    pub fn get_session_validation_result(&self, session: &Session) -> Option<ValidationResult> {
        let data = session.get(&self.session_key("result")).filter(|v| !v.is_null())?;
        ValidationResult::parse(&data.to_php_string())
    }

    /// Form::setSessionValidationResult()
    pub fn set_session_validation_result(&self, session: &mut Session, result: &ValidationResult, combine_with_existing: bool) {
        let mut result = result.clone();
        if combine_with_existing {
            if let Some(mut existing) = self.get_session_validation_result(session) {
                existing.combine_and(&result);
                result = existing;
            }
        }
        session.set(&self.session_key("result"), PhpValue::Str(result.serialize()));
    }

    /// Form::sessionMessage()
    pub fn session_message(&self, session: &mut Session, message: &str, ty: &str, cast: &str) {
        self.set_message(message, ty, cast);
        let mut result = self.get_session_validation_result(session).unwrap_or_default();
        result.add_field_message("", message, ty, cast);
        self.set_session_validation_result(session, &result, false);
    }

    /// Form::sessionError()
    pub fn session_error(&self, session: &mut Session, message: &str, ty: &str, cast: &str) {
        self.set_message(message, ty, cast);
        let mut result = self.get_session_validation_result(session).unwrap_or_default();
        result.add_field_error_cast("", message, ty, cast);
        self.set_session_validation_result(session, &result, false);
    }

    /// Form::sessionFieldError()
    pub fn session_field_error(&self, session: &mut Session, message: &str, field_name: &str, ty: &str, cast: &str) {
        self.set_message(message, ty, cast);
        let mut result = self.get_session_validation_result(session).unwrap_or_default();
        result.add_field_message(field_name, message, ty, cast);
        self.set_session_validation_result(session, &result, false);
    }

    /// FormMessage::getSchemaMessage()
    pub fn get_schema_message(&self) -> PhpValue {
        self.message.borrow().get_schema_message()
    }

    /// Form::loadMessagesFrom()
    pub fn load_messages_from(&self, result: &ValidationResult) {
        let fields = self.fields.borrow().clone();
        for m in &result.messages {
            let owner = if m.field_name.is_empty() { None } else { fields.data_field_by_name(&m.field_name) };
            match owner {
                Some(f) => f.borrow_mut().base_mut().message.append_message(&m.message, &m.message_type, &m.cast, true),
                None => self.append_message(&m.message, &m.message_type, &m.cast, true),
            }
        }
    }

    /// Form::setFieldMessage()
    pub fn set_field_message(&self, field_name: &str, message: &str, ty: &str, cast: &str) {
        let field = self.fields.borrow().data_field_by_name(field_name);
        if let Some(f) = field {
            f.borrow_mut().set_message(message, ty, cast);
        }
    }

    // ---- data ----

    /// Form::validate()
    pub fn validate(&self, t: &Translator) -> ValidationResult {
        let mut result = ValidationResult::new();
        // Automatically pass if the clicked button is exempt
        if self.action_is_validation_exempt(self.button_clicked().as_ref()) {
            return result;
        }
        for field in self.fields().items() {
            let r = field.borrow().validate(t);
            result.combine_and(&r);
        }
        let mut validator = self.validator.borrow_mut();
        if let Some(v) = validator.as_mut() {
            let r = v.validate(self, t);
            result.combine_and(&r);
        }
        drop(validator);
        self.load_messages_from(&result);
        result
    }

    /// getRecord(): the record the form's data was loaded from
    pub fn get_record(&self) -> Option<crate::orm::data_object::DataObject> {
        self.record.borrow().clone()
    }

    /// The `$this->record = $data` of loadDataFrom() with a DataObject (the caller loads its values)
    pub fn set_record(&self, record: Option<crate::orm::data_object::DataObject>) {
        *self.record.borrow_mut() = record;
    }

    /// Form::loadDataFrom($record) of a DataObject: it becomes the form's record and each data field the record
    /// has (`isset($data->$name)` or `hasField()`) gets its value (`$data->__get($name)`: getField() with the
    /// class overrides when the store is given), as an internal value unless MERGE_AS_SUBMITTED_VALUE. A
    /// dotted name (relField()) is left out. The fields' `$data` is the record's fields.
    pub fn load_data_from_object(&self, ds: Option<&crate::orm::DataStore>, obj: &crate::orm::data_object::DataObject, merge_strategy: i64, field_list: &[&str]) {
        use crate::orm::data_object_schema::DataObjectSchema;
        self.set_record(Some(obj.clone()));
        let submitted = merge_strategy & MERGE_AS_INTERNAL_VALUE != MERGE_AS_INTERNAL_VALUE && merge_strategy & MERGE_AS_SUBMITTED_VALUE == MERGE_AS_SUBMITTED_VALUE;
        let record = obj.record();
        let data = PhpValue::Array(record.iter().map(|(k, v)| (crate::php_serialize::Key::Str(k.clone()), v.clone())).collect());
        for (_, field) in self.fields().get_data_fields(true) {
            let name = field.borrow().get_name();
            if !field_list.is_empty() && !field_list.contains(&name.as_str()) {
                continue;
            }
            let exists = !name.contains('.') && (record.iter().any(|(k, _)| *k == name) || DataObjectSchema::field_spec(obj.class(), &name).is_some());
            let val = match (exists, ds) {
                (false, _) => PhpValue::Null,
                (true, Some(ds)) => obj.get_field_in(ds, &name).unwrap_or(PhpValue::Null),
                (true, None) => obj.get_field(&name),
            };
            let set_value = if exists {
                !val.loose_eq(&PhpValue::Bool(false)) || merge_strategy & MERGE_IGNORE_FALSEISH != MERGE_IGNORE_FALSEISH
            } else {
                merge_strategy & MERGE_CLEAR_MISSING == MERGE_CLEAR_MISSING
            };
            if set_value {
                let mut f = field.borrow_mut();
                if submitted {
                    f.set_submitted_value_with_data(val, &data);
                } else {
                    f.set_value_with_data(val, &data);
                }
            }
        }
    }

    /// Form::loadDataFrom() for array data (a record object: [`Form::load_data_from_object`])
    pub fn load_data_from(&self, data: &PhpValue, merge_strategy: i64, field_list: &[&str]) {
        let mut submitted = true;
        if merge_strategy & MERGE_AS_INTERNAL_VALUE == MERGE_AS_INTERNAL_VALUE {
            submitted = false;
        } else if merge_strategy & MERGE_AS_SUBMITTED_VALUE == MERGE_AS_SUBMITTED_VALUE {
            submitted = true;
        }
        let data_fields = self.fields().get_data_fields(true);
        for (_, field) in data_fields {
            let name = field.borrow().get_name();
            if !field_list.is_empty() && !field_list.contains(&name.as_str()) {
                continue;
            }
            if data.get(&format!("{name}_unchanged")).is_some_and(|v| !v.is_null()) {
                continue;
            }
            let (exists, val) = array_value(data, &name);
            let set_value = if exists {
                !val.loose_eq(&PhpValue::Bool(false)) || merge_strategy & MERGE_IGNORE_FALSEISH != MERGE_IGNORE_FALSEISH
            } else {
                merge_strategy & MERGE_CLEAR_MISSING == MERGE_CLEAR_MISSING
            };
            if set_value {
                let mut f = field.borrow_mut();
                if submitted {
                    f.set_submitted_value_with_data(val, data);
                } else {
                    f.set_value_with_data(val, data);
                }
            }
        }
    }

    /// Form::getData()
    pub fn get_data(&self) -> PhpValue {
        let mut data = PhpValue::arr();
        for (_, field) in self.fields.borrow().get_data_fields(true) {
            let f = field.borrow();
            let name = f.get_name();
            if !name.is_empty() && name != "0" {
                data.set(&name, f.data_value());
            }
        }
        data
    }

    // ---- rendering ----

    /// Form::forTemplate()
    pub fn for_template(&self, r: &Renderer) -> String {
        let out = match r.engine.find_template_typed(&self.get_templates(), None) {
            Some(t) => r.render_template(&t, Value::Obj(Rc::new(FormView(self.this()))), HashMap::new()),
            None => String::new(),
        };
        self.clear_message();
        out
    }
}

/// the array lookup of Form::loadDataFrom(): `$data[$name]`, the `.` → `_` name or array notation `Foo[bar][]`
fn array_value(data: &PhpValue, name: &str) -> (bool, PhpValue) {
    if data.has_key(name) {
        return (true, data.get(name).cloned().unwrap_or(PhpValue::Null));
    }
    let alt = name.replace('.', "_");
    if data.has_key(&alt) {
        return (true, data.get(&alt).cloned().unwrap_or(PhpValue::Null));
    }
    static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    // preg_match_all('/(.*)\[(.*)\]/U') – ungreedy
    let re = RE.get_or_init(|| regex::Regex::new(r"(.*?)\[(.*?)\]").unwrap());
    let caps: Vec<_> = re.captures_iter(name).collect();
    if caps.is_empty() {
        return (false, PhpValue::Null);
    }
    let base = &caps[0][1];
    let keys: Vec<&str> = caps.iter().map(|c| c.get(2).map_or("", |m| m.as_str())).collect();
    if !data.has_key(base) {
        return (false, PhpValue::Null);
    }
    let mut tmp = data.get(base).cloned().unwrap_or(PhpValue::Null);
    for key in keys {
        if tmp.truthy() && !key.is_empty() {
            tmp = tmp.get(key).cloned().unwrap_or(PhpValue::Null);
        } else if tmp.is_array() {
            tmp = tmp.values().into_iter().next().unwrap_or(PhpValue::Null);
        }
    }
    if tmp.truthy() {
        (true, tmp)
    } else {
        (false, PhpValue::Null)
    }
}

/// template scope of a Form
pub struct FormView(pub Rc<Form>);

/// `SilverStripe\Forms\Form_FieldMap` (Form::FieldMap()): every method is `$form->Fields()->fieldByName($method)`.
/// Template names come lower-cased: the top level field whose name matches case-insensitively.
pub struct FormFieldMap(pub Rc<Form>);

impl ViewData for FormFieldMap {
    fn lookup(&self, name: &str, _args: &[Value], _r: &Renderer) -> Option<Value> {
        let fields = self.0.fields();
        let field = fields.field_by_name(name).or_else(|| fields.items().into_iter().find(|c| c.borrow().get_name().trim().to_lowercase() == name));
        Some(field.map(|f| super::form_field::field_value(&f)).unwrap_or(Value::Null))
    }
}

impl ViewData for FormView {
    fn lookup(&self, name: &str, args: &[Value], r: &Renderer) -> Option<Value> {
        let f = &self.0;
        Some(match name {
            "includeformtag" => Value::Bool(f.include_form_tag.get()),
            // ViewableData::hasExtraClass($class)
            "hasextraclass" => Value::Bool(args.first().is_some_and(|c| f.has_extra_class(&c.raw(r)))),
            "attributeshtml" | "getattributeshtml" | "formattributes" => Value::html(f.get_attributes_html(&[])),
            "formname" => Value::text(f.form_name()),
            "name" | "getname" => Value::text(f.get_name()),
            "message" | "getmessage" => {
                let m = f.message.borrow();
                if m.get_message().is_empty() {
                    Value::Null
                } else if m.is_html() {
                    Value::html(m.get_message())
                } else {
                    Value::text(m.get_message())
                }
            }
            "messagetype" | "getmessagetype" => Value::text(f.message.borrow().get_message_type()),
            "messagecast" | "getmessagecast" => Value::opt_text(&f.message.borrow().message_cast),
            "legend" | "getlegend" => match f.get_legend() {
                Some(l) => Value::html(l.as_str()),
                None => Value::Null,
            },
            "fields" => f.fields().to_object_value(),
            "fieldmap" => Value::Obj(Rc::new(FormFieldMap(f.clone()))),
            "actions" => f.actions().to_object_value(),
            "hiddenfields" => f.hidden_fields().to_value(),
            "visiblefields" => f.visible_fields().to_value(),
            "formaction" => Value::text(f.form_action()),
            "formmethod" => Value::text(f.form_method()),
            "formhttpmethod" => Value::text(f.form_http_method()),
            "getenctype" | "enctype" => Value::text(f.get_enc_type()),
            "extraclass" => Value::text(f.extra_class()),
            "controller" | "getcontroller" => f.get_controller_value().unwrap_or(Value::Null),
            // FormMessageBootstrapExtension::getAlertType() (admin)
            "alerttype" | "getalerttype" => Value::text(alert_type(&f.message.borrow().get_message_type())),
            _ => return f.get_dynamic_data(name),
        })
    }

    fn for_template(&self, r: &Renderer) -> String {
        self.0.for_template(r)
    }
}

/// FormMessageBootstrapExtension::getAlertType()
pub fn alert_type(message_type: &str) -> String {
    match message_type {
        "good" => "alert-success",
        "bad" | "required" => "alert-danger",
        "validation" => "alert-danger validation",
        "warning" => "alert-warning",
        t => t,
    }
    .to_string()
}
