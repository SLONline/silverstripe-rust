//! `SilverStripe\Security\MemberAuthenticator\MemberLoginForm` – e-mail and password login form.

use std::rc::Rc;

use crate::forms::field_list::FieldList;
use crate::forms::form::{Form, FORM};
use crate::forms::form_action::FormAction;
use crate::forms::form_field::rc;
use crate::forms::checkbox_field::CheckboxField;
use crate::forms::hidden_field::HiddenField;
use crate::forms::literal_field::LiteralField;
use crate::forms::password_field::PasswordField;
use crate::forms::text_field::TextField;
use crate::forms::validation::required_fields_validator::RequiredFieldsValidator;
use crate::forms::validation::{CAST_TEXT, TYPE_INFO};
use crate::php_serialize::PhpValue;
use crate::security::login_form::{self, FormContext, LOGIN_FORM};
use crate::security::remember::token_expiry_days;
use crate::security::Member;

/// PHP class name `SilverStripe\Security\MemberAuthenticator\MemberLoginForm`.
pub const MEMBER_LOGIN_FORM: &str = "SilverStripe\\Security\\MemberAuthenticator\\MemberLoginForm";
const CLASSES: &[&str] = &[MEMBER_LOGIN_FORM, LOGIN_FORM, FORM];
/// MemberLoginForm.required_fields
const REQUIRED_FIELDS: &[&str] = &["Email", "Password"];
/// Security.remember_username / Security.autologin_enabled
fn remember_username() -> bool {
    crate::core::config::config::Config::for_class("SilverStripe\\Security\\Security").get_bool("remember_username")
}
const AUTOLOGIN_ENABLED: bool = true;
/// Security.lost_password_url
const LOST_PASSWORD_URL: &str = "/Security/lostpassword";

/// getFormFields() / getFormActions() of a MemberLoginForm (sub)class
pub type FieldsFactory = fn(&mut FormContext, &Form0) -> FieldList;

/// The state a subclass's getFormFields() can read before the Form exists (`$this` in PHP)
pub struct Form0 {
    /// The authenticator class the form belongs to.
    pub authenticator_class: String,
}

/// `MemberLoginForm`: the e-mail / password login form.
pub struct MemberLoginForm {
    /// The underlying framework form.
    pub form: Rc<Form>,
    /// `MemberLoginForm::$authenticator_class`
    pub authenticator_class: String,
    /// MemberLoginForm::$loggedInAsField
    pub logged_in_as_field: &'static str,
}

impl MemberLoginForm {
    /// MemberLoginForm::__construct($controller, $authenticatorClass, $name, $fields = null, $actions = null,
    /// $checkCurrentUser = true); `controller_link` = the handler's Link()
    pub fn new(
        ctx: &mut FormContext,
        controller_link: &str,
        authenticator_class: &str,
        name: &str,
        fields: Option<FieldList>,
        actions: Option<FieldList>,
        check_current_user: bool,
    ) -> MemberLoginForm {
        Self::construct(ctx, CLASSES, controller_link, authenticator_class, name, fields, actions, check_current_user, Self::get_form_fields, Self::get_form_actions)
    }

    /// the constructor body shared with the subclasses (their getFormFields()/getFormActions() and classes)
    #[allow(clippy::too_many_arguments)]
    pub fn construct(
        ctx: &mut FormContext,
        classes: &[&'static str],
        controller_link: &str,
        authenticator_class: &str,
        name: &str,
        fields: Option<FieldList>,
        actions: Option<FieldList>,
        check_current_user: bool,
        get_form_fields: FieldsFactory,
        get_form_actions: FieldsFactory,
    ) -> MemberLoginForm {
        let this = Form0 { authenticator_class: authenticator_class.to_string() };
        let mut logout_action = None;
        let (fields, actions) = if check_current_user && ctx.current_user.is_some() {
            logout_action = Some(ctx.logout_url());
            let fields = FieldList::new(vec![rc(HiddenField::new("AuthenticationMethod", None, PhpValue::str(authenticator_class)))]);
            let actions = FieldList::new(vec![rc(FormAction::new(
                "logout",
                &ctx.t.t("SilverStripe\\Security\\Member.BUTTONLOGINOTHER", "Log in as someone else", &[]),
            ))]);
            (fields, actions)
        } else {
            let fields = fields.unwrap_or_else(|| get_form_fields(ctx, &this));
            let actions = actions.unwrap_or_else(|| get_form_actions(ctx, &this));
            (fields, actions)
        };
        let token = ctx.security_token();
        let form = Form::new(classes, name, Some(fields), Some(actions), None, None);
        // Reduce attack surface by enforcing POST requests
        form.set_form_method("POST", Some(true));
        form.set_controller_link(Some(controller_link));
        let this = MemberLoginForm { form, authenticator_class: authenticator_class.to_string(), logged_in_as_field: "FirstName" };
        this.restore_form_state(ctx);
        // the token is set after restoreFormState() in Form::__construct()
        this.form.enable_security_token(token);
        if let Some(a) = logout_action {
            this.form.set_form_action(&a);
        }
        this.form.set_validator(Some(Box::new(RequiredFieldsValidator::new(REQUIRED_FIELDS))));
        this
    }

    /// MemberLoginForm::getFormFields()
    fn get_form_fields(ctx: &mut FormContext, this: &Form0) -> FieldList {
        let back_url = match ctx.req.get_var("BackURL").filter(|b| !b.is_empty()) {
            Some(b) => Some(PhpValue::Str(b)),
            None => ctx.session.get("BackURL").cloned(),
        };
        let label = ctx.t.t("SilverStripe\\Security\\Member.EMAIL", "Email", &[]);
        let email_field = rc(TextField::new("Email", Some(PhpValue::Str(label)), PhpValue::Null, None));
        email_field.borrow_mut().base_mut().set_attribute("autofocus", "true");
        let fields = FieldList::new(vec![
            rc(HiddenField::new("AuthenticationMethod", None, PhpValue::str(this.authenticator_class.as_str()))),
            email_field.clone(),
            rc(PasswordField::new("Password", Some(PhpValue::Str(ctx.t.t("SilverStripe\\Security\\Member.PASSWORD", "Password", &[]))), PhpValue::Null)),
        ]);
        if remember_username() {
            let email = ctx.session.get("SessionForms.MemberLoginForm.Email").cloned().unwrap_or(PhpValue::Null);
            email_field.borrow_mut().set_value(email);
        } else {
            email_field.borrow_mut().base_mut().set_attribute("autocomplete", "off");
        }
        if AUTOLOGIN_ENABLED {
            let count = [("count", token_expiry_days().to_string())];
            let remember = rc(CheckboxField::new(
                "Remember",
                Some(PhpValue::Str(ctx.t.t("SilverStripe\\Security\\Member.KEEP_ME_SIGNED_IN", "Keep me signed in for {count} days", &count))),
                PhpValue::Null,
            ));
            remember.borrow_mut().base_mut().set_attribute(
                "title",
                ctx.t.t(
                    "SilverStripe\\Security\\Member.KEEP_ME_SIGNED_IN_TOOLTIP",
                    "You will remain authenticated on this device for {count} days. Only use this feature if you trust the device you are using.",
                    &count,
                ),
            );
            fields.push(remember);
        }
        if let Some(b) = back_url.filter(|b| !b.is_null()) {
            fields.push(rc(HiddenField::new("BackURL", Some(PhpValue::str("BackURL")), b)));
        }
        fields
    }

    /// MemberLoginForm::getFormActions()
    fn get_form_actions(ctx: &mut FormContext, _this: &Form0) -> FieldList {
        FieldList::new(vec![
            rc(FormAction::new("doLogin", &ctx.t.t("SilverStripe\\Security\\Member.BUTTONLOGIN", "Log in", &[]))),
            rc(LiteralField::new(
                "forgotPassword",
                &format!(
                    "<p id=\"ForgotPassword\"><a href=\"{LOST_PASSWORD_URL}\">{}</a></p>",
                    ctx.t.t("SilverStripe\\Security\\Member.BUTTONLOSTPASSWORD", "I've lost my password", &[])
                ),
            )),
        ])
    }

    /// MemberLoginForm::restoreFormState()
    pub fn restore_form_state(&self, ctx: &mut FormContext) {
        let session = &mut *ctx.session;
        let current_user: Option<&Member> = ctx.current_user.as_deref();
        self.form.restore_form_state(session);
        let force_message = session.get("MemberLoginForm.force_message").is_some_and(|v| v.truthy());
        if let Some(member) = current_user.filter(|_| !force_message) {
            let name = match self.logged_in_as_field {
                "FirstName" => member.first_name.clone().unwrap_or_default(),
                "Surname" => member.surname.clone().unwrap_or_default(),
                _ => member.email.clone().unwrap_or_default(),
            };
            let message = ctx.t.t("SilverStripe\\Security\\Member.LOGGEDINAS", "You're logged in as {name}.", &[("name", name)]);
            self.form.set_message(&message, TYPE_INFO, CAST_TEXT);
        }
        // Reset forced message
        if force_message {
            session.set("MemberLoginForm.force_message", PhpValue::Bool(false));
        }
    }

    /// LoginForm::setAuthenticatorClass()
    pub fn set_authenticator_class(&mut self, class: &str) {
        self.authenticator_class = class.to_string();
        login_form::set_authenticator_class(&self.form, class);
    }

    /// MemberLoginForm::getAuthenticatorName()
    pub fn get_authenticator_name(&self, ctx: &FormContext) -> String {
        ctx.t.t(&format!("{MEMBER_LOGIN_FORM}.AUTHENTICATORNAME"), "E-mail & Password", &[])
    }
}
