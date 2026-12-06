//! `SilverStripe\Security\MemberAuthenticator\LostPasswordForm` – the e-mail field of the password reset.

use super::member_login_form::{Form0, MemberLoginForm, MEMBER_LOGIN_FORM};
use crate::forms::email_field::EmailField;
use crate::forms::field_list::FieldList;
use crate::forms::form::FORM;
use crate::forms::form_action::FormAction;
use crate::forms::form_field::rc;
use crate::forms::text_field::TextField;
use crate::php_serialize::PhpValue;
use crate::security::login_form::{FormContext, LOGIN_FORM};

/// PHP class name `SilverStripe\Security\MemberAuthenticator\LostPasswordForm`.
pub const LOST_PASSWORD_FORM: &str = "SilverStripe\\Security\\MemberAuthenticator\\LostPasswordForm";
const CLASSES: &[&str] = &[LOST_PASSWORD_FORM, MEMBER_LOGIN_FORM, LOGIN_FORM, FORM];
/// Member.unique_identifier_field
fn unique_identifier_field() -> String {
    crate::core::config::config::Config::for_class("SilverStripe\\Security\\Member").get_string("unique_identifier_field").unwrap_or_default()
}

/// LostPasswordForm extends MemberLoginForm: the same object with other fields and actions
pub struct LostPasswordForm;

impl LostPasswordForm {
    /// MemberLoginForm::__construct() with LostPasswordForm's getFormFields()/getFormActions()
    pub fn new(
        ctx: &mut FormContext,
        controller_link: &str,
        authenticator_class: &str,
        name: &str,
        check_current_user: bool,
    ) -> MemberLoginForm {
        MemberLoginForm::construct(
            ctx,
            CLASSES,
            controller_link,
            authenticator_class,
            name,
            None,
            None,
            check_current_user,
            Self::get_form_fields,
            Self::get_form_actions,
        )
    }

    /// LostPasswordForm::getFormFields()
    fn get_form_fields(ctx: &mut FormContext, _this: &Form0) -> FieldList {
        let label = PhpValue::Str(ctx.t.t("SilverStripe\\Security\\Member.EMAIL", "Email", &[]));
        let email_field = if &unique_identifier_field() == "Email" {
            rc(EmailField::new("Email", Some(label), PhpValue::Null, None))
        } else {
            // This field needs to still be called Email, but we can re-label it
            rc(TextField::new("Email", Some(label), PhpValue::Null, None))
        };
        FieldList::new(vec![email_field])
    }

    /// LostPasswordForm::getFormActions()
    fn get_form_actions(ctx: &mut FormContext, _this: &Form0) -> FieldList {
        FieldList::new(vec![rc(FormAction::new(
            "forgotPassword",
            &ctx.t.t("SilverStripe\\Security\\Security.BUTTONSEND", "Send me the password reset link", &[]),
        ))])
    }
}
