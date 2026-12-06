//! `SilverStripe\Forms\ConfirmedPasswordField` – two password fields (password + confirmation) with a password
//! strength indicator, optionally hidden behind a "Change Password" link (showOnClick) and an optional
//! "current password" field.
//!
//! Security::getCurrentUser() is passed in as `current_user` (the password check of the applicable
//! authenticators). The `strength` action is ConfirmedPasswordField::strength(); its owner routes it.

use std::rc::{Rc, Weak};

use super::field_list::FieldList;
use super::form::Form;
use super::form_field::{self, FieldRc, FormField, FormFieldTrait, Props};
use super::hidden_field::HiddenField;
use super::literal_field::LiteralField;
use super::password_field::PasswordField;
use crate::control::join_links;
use crate::forms::validation::ValidationResult;
use crate::php_serialize::PhpValue;
use crate::view::html::HTML;
use crate::view::i18n::Translator;
use crate::view::render::Renderer;
use crate::view::value::Value;

/// PHP class name `SilverStripe\Forms\ConfirmedPasswordField`.
pub const CONFIRMED_PASSWORD_FIELD: &str = "SilverStripe\\Forms\\ConfirmedPasswordField";
const ANCESTRY: &[&str] = &[CONFIRMED_PASSWORD_FIELD, form_field::FORM_FIELD];
const CLASS: &str = CONFIRMED_PASSWORD_FIELD;

/// PasswordStrength::STRENGTH_MEDIUM
pub const STRENGTH_MEDIUM: i64 = 2;

/// `ConfirmedPasswordField`: two password fields (password + confirmation) with a password strength indicator,
/// optionally hidden behind a "Change Password" link (showOnClick) and an optional "current password" field.
#[derive(Clone)]
pub struct ConfirmedPasswordField {
    /// The parent class part (`FormField`); PHP inheritance is modelled by embedding.
    pub form_field: FormField,
    /// `$minLength`: minimum length of the password (0: none).
    pub min_length: i64,
    /// `$maxLength`: maximum length of the password (0: none).
    pub max_length: i64,
    /// `$isOnMemberForm`: whether the field is on a member form.
    pub is_on_member_form: bool,
    /// `$requireStrongPassword`: validate the password strength (see `min_password_strength`).
    pub require_strong_password: bool,
    /// `$canBeEmpty`: allow an empty password (e.g. when it is set for the first time).
    pub can_be_empty: bool,
    /// `$minPasswordStrength`: minimum strength score when `require_strong_password` is set (default
    /// `STRENGTH_MEDIUM`).
    pub min_password_strength: i64,
    /// `$randomPasswordCallback !== null`
    pub has_random_password_callback: bool,
    /// `$showOnClick`: hide the password fields behind a "Change Password" link.
    pub show_on_click: bool,
    /// `$requireExistingPassword`: ask for the current password first.
    pub require_existing_password: bool,
    /// `$confirmValue`: the submitted confirmation value.
    pub confirm_value: PhpValue,
    /// `$currentPasswordValue`: the submitted "current password" value.
    pub current_password_value: PhpValue,
    /// `$showOnClickTitle`: the title of the link that shows the password fields.
    pub show_on_click_title: String,
    /// `$children`: the child fields (`_Password`, `_PasswordStrength`, `_ConfirmPassword`, optionally the visibility
    /// and current-password fields).
    pub children: FieldList,
    /// `$passwordField`: the `<name>[_Password]` PasswordField.
    pub password_field: FieldRc,
    /// `$passwordStrengthField`: the `<name>[_PasswordStrength]` LiteralField holding the strength indicator.
    pub password_strength_field: FieldRc,
    /// `$confirmPasswordfield`: the `<name>[_ConfirmPassword]` PasswordField.
    pub confirm_password_field: FieldRc,
    /// `$hiddenField`: the `<name>[_PasswordFieldVisible]` HiddenField used with `show_on_click`.
    pub hidden_field: Option<FieldRc>,
    /// `_t('...RANDOM_IF_EMPTY')` and `_t('...CURRENT_PASSWORD')` resolved at construction
    random_if_empty_text: String,
    current_password_title: String,
    /// `_t('SilverStripe\\Security\\Member.PASSWORD', 'Password')`
    password_title: String,
    /// Security::getCurrentUser(), reduced to `$authenticator->checkPassword($member, $password)->isValid()`
    pub current_user: Option<Rc<dyn Fn(&str) -> bool>>,
    /// `_t()` texts of validate() resolved at construction (strong password, logged in, current password error)
    validation_texts: [String; 3],
}

impl ConfirmedPasswordField {
    /// ConfirmedPasswordField::strength(): the strength of the posted JSON `{"password": …}` as
    /// `{"strength", "message", "tooLow"}` (200, application/json) or a 400 without a body
    pub fn strength(is_post: bool, body: &[u8], t: &Translator) -> (u16, Option<String>) {
        let json: Option<serde_json::Value> = serde_json::from_slice(body).ok();
        let password = match json {
            Some(serde_json::Value::Object(o)) if is_post && !o.is_empty() => match o.get("password") {
                Some(serde_json::Value::String(s)) => Some(s.clone()),
                None => None,
                Some(serde_json::Value::Bool(b)) => Some(if *b { "1".into() } else { String::new() }),
                Some(serde_json::Value::Number(n)) => Some(match n.as_i64() {
                    Some(i) => i.to_string(),
                    None => PhpValue::Float(n.as_f64().unwrap_or(0.0)).to_php_string(),
                }),
                // estimateStrength(string) on null or an array: TypeError
                Some(_) => return (500, None),
            },
            _ => None,
        };
        let Some(password) = password else { return (400, None) };
        let strength = crate::security::password::estimate_strength(&password);
        let label = Self::get_strength_label(strength, t);
        let message = t.t(&format!("{CLASS}.STRENGTH"), "Password strength: {strengthLabel}", &[("strengthLabel", label)]);
        let too_low = t.t(&format!("{CLASS}.VALIDATIONSTRONGPASSWORD"), "The password strength is too low. Please use a stronger password.", &[]);
        let out = PhpValue::assoc(vec![
            ("strength", PhpValue::Int(i64::from(strength))),
            ("message", PhpValue::str(&message)),
            ("tooLow", PhpValue::str(&too_low)),
        ]);
        (200, Some(out.json_encode()))
    }

    /// ConfirmedPasswordField::getStrengthLabel()
    fn get_strength_label(strength: u8, t: &Translator) -> String {
        let (key, default) = match strength {
            0 => ("VERYWEAK", "Very weak"),
            1 => ("WEAK", "Weak"),
            2 => ("MEDIUM", "Medium"),
            3 => ("STRONG", "Strong"),
            _ => ("VERYSTRONG", "Very strong"),
        };
        t.t(&format!("{CLASS}.{key}"), default, &[])
    }

    /// ConfirmedPasswordField::__construct($name, $title = null, $value = "", $form = null, $showOnClick = false,
    /// $titleConfirmField = null)
    pub fn new(
        t: &Translator,
        name: &str,
        title: Option<&str>,
        value: PhpValue,
        show_on_click: bool,
        title_confirm_field: Option<&str>,
    ) -> ConfirmedPasswordField {
        let title = title.map(str::to_string).unwrap_or_else(|| t.t("SilverStripe\\Security\\Member.PASSWORD", "Password", &[]));
        let password_field = form_field::rc(PasswordField::new(&format!("{name}[_Password]"), Some(PhpValue::str(title.as_str())), PhpValue::str("")));
        let password_strength_field =
            form_field::rc(LiteralField::new(&format!("{name}[_PasswordStrength]"), "<div class=\"passwordstrength\"></div>"));
        let confirm_title = title_confirm_field
            .map(str::to_string)
            .unwrap_or_else(|| t.t("SilverStripe\\Security\\Member.CONFIRMPASSWORD", "Confirm Password", &[]));
        let confirm_password_field =
            form_field::rc(PasswordField::new(&format!("{name}[_ConfirmPassword]"), Some(PhpValue::Str(confirm_title)), PhpValue::str("")));
        let children = FieldList::new(vec![password_field.clone(), password_strength_field.clone(), confirm_password_field.clone()]);
        let mut hidden_field = None;
        if show_on_click {
            let h = form_field::rc(HiddenField::new(&format!("{name}[_PasswordFieldVisible]"), None, PhpValue::Null));
            h.borrow_mut().base_mut().add_extra_class("no-change-track");
            children.push(h.clone());
            hidden_field = Some(h);
        }
        for child in children.items() {
            child.borrow_mut().base_mut().set_attribute("autocomplete", "off");
        }
        let mut f = ConfirmedPasswordField {
            form_field: FormField::new(name, Some(PhpValue::Str(title))),
            min_length: 0,
            max_length: 0,
            is_on_member_form: false,
            require_strong_password: false,
            can_be_empty: false,
            min_password_strength: STRENGTH_MEDIUM,
            has_random_password_callback: false,
            show_on_click,
            require_existing_password: false,
            confirm_value: PhpValue::Null,
            current_password_value: PhpValue::Null,
            show_on_click_title: String::new(),
            children,
            password_field,
            password_strength_field,
            confirm_password_field,
            hidden_field,
            random_if_empty_text: t.t(
                &format!("{CLASS}.RANDOM_IF_EMPTY"),
                "If this is left blank then a random password will be automatically generated.",
                &[],
            ),
            password_title: t.t("SilverStripe\\Security\\Member.PASSWORD", "Password", &[]),
            current_password_title: t.t("SilverStripe\\Security\\Member.CURRENT_PASSWORD", "Current Password", &[]),
            current_user: None,
            validation_texts: [
                t.t(&format!("{CLASS}.VALIDATIONSTRONGPASSWORD"), "The password strength is too low. Please use a stronger password.", &[]),
                t.t(&format!("{CLASS}.LOGGED_IN_ERROR"), "You must be logged in to change your password.", &[]),
                t.t(&format!("{CLASS}.CURRENT_PASSWORD_ERROR"), "The current password you have entered is not correct.", &[]),
            ],
        };
        f.form_field.schema_data_type = Some(form_field::SCHEMA_DATA_TYPE_STRUCTURAL.into());
        f.set_value(value);
        f
    }

    /// ConfirmedPasswordField::setCanBeEmpty()
    pub fn set_can_be_empty(&mut self, value: bool) {
        self.can_be_empty = value;
        self.update_right_title();
    }

    /// ConfirmedPasswordField::setRandomPasswordCallback() (only whether one is set matters here)
    pub fn set_random_password_callback(&mut self, has_callback: bool) {
        self.has_random_password_callback = has_callback;
        self.update_right_title();
    }

    /// ConfirmedPasswordField::setRightTitle(): sets the title of all children
    pub fn set_right_title(&mut self, title: Option<&str>) {
        for field in self.children.items() {
            field.borrow_mut().base_mut().right_title = title.map(str::to_string);
        }
    }

    /// ConfirmedPasswordField::setChildrenTitles()
    pub fn set_children_titles(&mut self, titles: &PhpValue) {
        let expected = if self.require_existing_password { 3 } else { 2 };
        if !titles.is_array() || titles.count() != expected {
            return;
        }
        let mut titles: Vec<PhpValue> = titles.values();
        for field in self.children.items() {
            if field.borrow().is_a(super::dataless_field::DATALESS_FIELD) {
                continue;
            }
            if !titles.is_empty() {
                field.borrow_mut().set_title(titles.remove(0));
            }
        }
    }

    /// ConfirmedPasswordField::isSaveable()
    pub fn is_saveable(&self) -> bool {
        !self.show_on_click || self.hidden_field.as_ref().is_some_and(|h| h.borrow().get_value().truthy())
    }

    /// ConfirmedPasswordField::setRequireExistingPassword()
    pub fn set_require_existing_password(&mut self, show: bool) {
        if show == self.require_existing_password {
            return;
        }
        self.require_existing_password = show;
        let current_name = format!("{}[_CurrentPassword]", self.get_name());
        if show {
            let f = form_field::rc(PasswordField::new(&current_name, Some(PhpValue::str(self.current_password_title.as_str())), PhpValue::str("")));
            self.children.unshift(f);
        } else {
            self.children.remove_by_name(&current_name, true);
        }
    }

    /// ConfirmedPasswordField::setIsOnMemberForm()
    pub fn set_is_on_member_form(&mut self, value: bool) {
        self.is_on_member_form = value;
    }

    /// ConfirmedPasswordField::setRequireStrongPassword()
    pub fn set_require_strong_password(&mut self, value: bool) {
        self.require_strong_password = value;
    }

    /// ConfirmedPasswordField::getMinPasswordStrengthForEvaluation()
    fn get_min_password_strength_for_evaluation(&self) -> i64 {
        let mut values = vec![-1];
        if self.require_strong_password {
            values.push(self.min_password_strength);
        }
        if self.is_on_member_form {
            // Member::password_validator() is an EntropyPasswordValidator
            values.push(crate::security::password::ENTROPY_PASSWORD_VALIDATOR_STRENGTH);
        }
        values.into_iter().max().unwrap_or(-1)
    }

    /// ConfirmedPasswordField::updateRightTitle()
    fn update_right_title(&mut self) {
        let text = self.random_if_empty_text.clone();
        let right_title = self.password_field.borrow().base().right_title.clone().unwrap_or_default();
        let mut right_title = right_title.replace(&text, "").trim().to_string();
        if self.can_be_empty && self.has_random_password_callback {
            right_title = format!("{text} {right_title}");
        }
        self.password_field.borrow_mut().base_mut().right_title = Some(right_title).filter(|r| !r.is_empty() && r != "0");
    }

    /// ConfirmedPasswordField::getAttributesHTMLForChild()
    fn get_attributes_html_for_child(&self, child: &dyn FormFieldTrait) -> String {
        let mut attributes = child.get_attributes_html(&[]);
        if !attributes.contains("required=\"required\"") && self.required() {
            attributes.push_str(" required=\"required\" aria-required=\"true\"");
        }
        attributes
    }

    /// FormField::Link($action)
    fn link(&self, action: &str) -> String {
        let form_action = self.form_field.get_form().map(|f| f.form_action()).unwrap_or_default();
        join_links(&[&form_action, &format!("field/{}", self.get_name()), action])
    }

    /// ConfirmedPasswordField::validate() – the checks before the (empty) field validators
    fn validate_passwords(&self, t: &Translator, result: &mut ValidationResult) {
        let name = self.form_field.name.clone();
        self.password_field.borrow_mut().set_value(self.form_field.value.clone());
        self.confirm_password_field.borrow_mut().set_value(self.confirm_value.clone());
        let value = self.password_field.borrow().get_value();
        let confirm = self.confirm_password_field.borrow().get_value();
        if !value.loose_eq(&confirm) {
            result.add_field_error(&name, &t.t("SilverStripe\\Forms\\Form.VALIDATIONPASSWORDSDONTMATCH", "Passwords don't match", &[]), "validation");
            return;
        }
        if !self.can_be_empty && (!value.truthy() || !confirm.truthy()) {
            result.add_field_error(&name, &t.t("SilverStripe\\Forms\\Form.VALIDATIONPASSWORDSNOTEMPTY", "Passwords can't be empty", &[]), "validation");
            return;
        }
        let (min, max) = (self.min_length, self.max_length);
        if min != 0 || max != 0 {
            let (lo, hi, message) = if min != 0 && max != 0 {
                (min, Some(max), t.t(&format!("{CLASS}.BETWEEN"), "Passwords must be {min} to {max} characters long.", &[("min", min.to_string()), ("max", max.to_string())]))
            } else if min != 0 {
                (min, None, t.t(&format!("{CLASS}.ATLEAST"), "Passwords must be at least {min} characters long.", &[("min", min.to_string())]))
            } else {
                (0, Some(max), t.t(&format!("{CLASS}.MAXIMUM"), "Passwords must be at most {max} characters long.", &[("max", max.to_string())]))
            };
            // '/^.{min,max}$/', '/^.{min}.*$/', '/^.{0,max}$/' (without the u modifier: bytes, no newlines)
            let v = value.to_php_string();
            let v = v.strip_suffix('\n').unwrap_or(&v);
            let matches = !v.contains('\n') && {
                let len = v.len() as i64;
                len >= lo && hi.is_none_or(|h| len <= h)
            };
            if value.truthy() && !matches {
                result.add_field_error(&name, &message, "validation");
                return;
            }
        }
        if self.require_strong_password
            && !value.to_php_string().is_empty()
            && i64::from(crate::security::password::estimate_strength(&value.to_php_string())) < self.min_password_strength
        {
            result.add_field_error(&name, &self.validation_texts[0], "validation");
            return;
        }
        if value.truthy() && self.require_existing_password {
            if !self.current_password_value.truthy() {
                result.add_field_error(&name, &t.t(&format!("{CLASS}.CURRENT_PASSWORD_MISSING"), "You must enter your current password.", &[]), "validation");
                return;
            }
            let Some(check_password) = &self.current_user else {
                result.add_field_error(&name, &self.validation_texts[1], "validation");
                return;
            };
            if !check_password(&self.current_password_value.to_php_string()) {
                result.add_field_error(&name, &self.validation_texts[2], "validation");
            }
        }
    }
}

impl FormFieldTrait for ConfirmedPasswordField {
    crate::form_field_boilerplate!(form_field);
    crate::form_field_clone!();
    /// ConfirmedPasswordField::saveInto(): a random password for a blank value when the field can be empty and
    /// has the callback (`$this->canBeEmtpy` of PHP is always null: a blank value is not saved)
    fn save_into(&self, ds: &crate::orm::DataStore, record: &mut crate::orm::data_object::DataObject) -> Result<(), crate::orm::data_object::OrmError> {
        if !self.is_saveable() {
            return Ok(());
        }
        let mut value = self.form_field.value.clone();
        if !value.truthy() && self.can_be_empty && self.has_random_password_callback {
            value = PhpValue::Str(crate::security::password::generate_random_password());
        }
        if value.truthy() {
            record.set_casted_field(ds, &self.get_name(), value);
        }
        Ok(())
    }
    /// ConfirmedPasswordField::performReadonlyTransformation()
    fn perform_readonly_transformation(&self) -> FieldRc {
        let field = form_field::casted_copy(self, form_field::rc(super::readonly_field::ReadonlyField::new(&self.form_field.name, None, PhpValue::Null)));
        let title = if self.form_field.title.truthy() { self.form_field.title.clone() } else { PhpValue::str(self.password_title.as_str()) };
        field.borrow_mut().set_title(title);
        field.borrow_mut().set_value(PhpValue::str("*****"));
        field
    }
    /// ConfirmedPasswordField::performDisabledTransformation()
    fn perform_disabled_transformation(&self) -> FieldRc {
        self.perform_readonly_transformation()
    }

    fn class_ancestry(&self) -> &'static [&'static str] {
        ANCESTRY
    }
    /// ConfirmedPasswordField::Title()
    fn title(&self) -> PhpValue {
        PhpValue::Null
    }
    /// ConfirmedPasswordField::setTitle()
    fn set_title(&mut self, title: PhpValue) {
        self.password_field.borrow_mut().set_title(title.clone());
        self.form_field.title = title;
    }
    /// ConfirmedPasswordField::setName()
    fn set_name(&mut self, name: &str) {
        self.password_field.borrow_mut().set_name(&format!("{name}[_Password]"));
        self.confirm_password_field.borrow_mut().set_name(&format!("{name}[_ConfirmPassword]"));
        if let Some(h) = &self.hidden_field {
            h.borrow_mut().set_name(&format!("{name}[_PasswordFieldVisible]"));
        }
        self.form_field.name = name.into();
    }
    /// ConfirmedPasswordField::setValue()
    fn set_value(&mut self, value: PhpValue) {
        let old_value = self.form_field.value.clone();
        let old_confirm_value = self.confirm_value.clone();
        if value.is_array() {
            self.form_field.value = value.get("_Password").cloned().unwrap_or(PhpValue::Null);
            self.confirm_value = value.get("_ConfirmPassword").cloned().unwrap_or(PhpValue::Null);
            self.current_password_value = match value.get("_CurrentPassword") {
                Some(v) if self.require_existing_password && !v.is_null() => v.clone(),
                _ => PhpValue::Null,
            };
            if self.show_on_click {
                if let Some(v) = value.get("_PasswordFieldVisible").filter(|v| !v.is_null()) {
                    if let Some(h) = self.children.field_by_name(&format!("{}[_PasswordFieldVisible]", self.get_name())) {
                        h.borrow_mut().set_value(v.clone());
                    }
                }
            }
        } else if value.truthy() || self.can_be_empty {
            self.form_field.value = value.clone();
            self.confirm_value = value;
        }
        if !old_value.loose_eq(&self.form_field.value) {
            if let Some(f) = self.children.field_by_name(&format!("{}[_Password]", self.get_name())) {
                f.borrow_mut().set_value(self.form_field.value.clone());
            }
        }
        if !old_confirm_value.loose_eq(&self.confirm_value) {
            if let Some(f) = self.children.field_by_name(&format!("{}[_ConfirmPassword]", self.get_name())) {
                f.borrow_mut().set_value(self.confirm_value.clone());
            }
        }
    }
    fn set_submitted_value(&mut self, value: PhpValue) {
        self.set_value(value)
    }
    /// ConfirmedPasswordField::Required()
    fn required(&self) -> bool {
        !self.can_be_empty || form_field::required(self)
    }
    /// ConfirmedPasswordField::setForm()
    fn set_form(&mut self, form: Option<Weak<Form>>) {
        for field in self.children.items() {
            field.borrow_mut().set_form(form.clone());
        }
        self.form_field.form = form;
    }
    /// ConfirmedPasswordField::Field()
    fn field(&self, r: &Renderer, _props: Props) -> String {
        let mut field_content = String::new();
        for field in self.children.items() {
            {
                let mut f = field.borrow_mut();
                f.set_disabled(self.is_disabled());
                f.set_readonly(self.is_readonly());
                for (k, v) in self.form_field.attributes.entries() {
                    f.base_mut().set_attribute(&k.to_value().to_php_string(), v.clone());
                }
                if f.get_name().ends_with("[_Password]") {
                    let min_strength = self.get_min_password_strength_for_evaluation();
                    if min_strength != -1 {
                        f.base_mut().set_attribute("data-min-strength", PhpValue::Int(min_strength));
                        f.base_mut().set_attribute("data-strength-url", PhpValue::Str(self.link("strength")));
                    }
                }
            }
            let f = field.borrow();
            let mut props = Props::new();
            props.insert("AttributesHTML".into(), Value::html(self.get_attributes_html_for_child(f.as_dyn())));
            field_content.push_str(&f.field_holder(r, props));
        }
        if !self.show_on_click {
            return field_content;
        }
        let title = if !self.show_on_click_title.is_empty() && self.show_on_click_title != "0" {
            self.show_on_click_title.clone()
        } else {
            r.engine.i18n.t(&format!("{CLASS}.SHOWONCLICKTITLE"), "Change Password", &[])
        };
        let visible = self.hidden_field.as_ref().is_some_and(|h| h.borrow().get_value().truthy());
        let classes = if visible { "showOnClickContainer" } else { "showOnClickContainer d-none" };
        let container = HTML::create_tag("div", &[("class", PhpValue::str(classes))], Some(&field_content));
        let action_link = HTML::create_tag("a", &[("href", PhpValue::str("#"))], Some(&title));
        HTML::create_tag("div", &[("class", PhpValue::str("showOnClick"))], Some(&format!("{action_link}\n{container}")))
    }
    /// ConfirmedPasswordField::validate()
    fn validate(&self, t: &Translator) -> ValidationResult {
        if !self.is_saveable() {
            return form_field::validate(self, t);
        }
        let mut result = form_field::validate(self, t);
        self.validate_passwords(t, &mut result);
        result
    }
    fn lookup(&self, name: &str, args: &[Value], r: &Renderer) -> Option<Value> {
        match name {
            "children" | "getchildren" => Some(self.children.to_value()),
            "showonclicktitle" | "getshowonclicktitle" => Some(Value::text(self.show_on_click_title.as_str())),
            _ => form_field::lookup(self, name, args, r),
        }
    }
}
