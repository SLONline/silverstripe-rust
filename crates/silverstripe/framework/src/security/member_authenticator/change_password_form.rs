//! `SilverStripe\Security\MemberAuthenticator\ChangePasswordForm` – new password (and the current one for a
//! logged in member).

use std::rc::Rc;

use crate::forms::confirmed_password_field::ConfirmedPasswordField;
use crate::forms::field_list::FieldList;
use crate::forms::form::{Form, FORM};
use crate::forms::form_action::FormAction;
use crate::forms::form_field::rc;
use crate::forms::hidden_field::HiddenField;
use crate::php_serialize::PhpValue;
use crate::security::login_form::FormContext;

/// PHP class name `SilverStripe\Security\MemberAuthenticator\ChangePasswordForm`.
pub const CHANGE_PASSWORD_FORM: &str = "SilverStripe\\Security\\MemberAuthenticator\\ChangePasswordForm";
const CLASSES: &[&str] = &[CHANGE_PASSWORD_FORM, FORM];

/// `ChangePasswordForm`: the change-password form.
pub struct ChangePasswordForm {
    /// The underlying framework form.
    pub form: Rc<Form>,
}

impl ChangePasswordForm {
    /// ChangePasswordForm::__construct($controller, $name); `controller_link` = ChangePasswordHandler::Link(),
    /// `back_url` = `$controller->getBackURL()`, `check_password` = the password check of the current user
    pub fn new(
        ctx: &mut FormContext,
        controller_link: &str,
        name: &str,
        back_url: Option<String>,
        check_password: Option<Rc<dyn Fn(&str) -> bool>>,
    ) -> ChangePasswordForm {
        let back_url = back_url.or_else(|| ctx.session.get_str("BackURL")).filter(|b| !b.is_empty() && b != "0");
        let fields = Self::get_form_fields(ctx, check_password);
        let actions = Self::get_form_actions(ctx);
        if let Some(b) = back_url {
            fields.push(rc(HiddenField::new("BackURL", Some(PhpValue::Bool(false)), PhpValue::Str(b))));
        }
        let token = ctx.security_token();
        let form = Form::new(CLASSES, name, Some(fields), Some(actions), None, None);
        form.set_controller_link(Some(controller_link));
        form.restore_form_state(ctx.session);
        // the token is set after restoreFormState() in Form::__construct()
        form.enable_security_token(token);
        ChangePasswordForm { form }
    }

    /// ChangePasswordForm::getFormFields()
    fn get_form_fields(ctx: &mut FormContext, check_password: Option<Rc<dyn Fn(&str) -> bool>>) -> FieldList {
        let mut field = ConfirmedPasswordField::new(
            ctx.t,
            "Password",
            Some(&ctx.t.t("SilverStripe\\Security\\Member.NEWPASSWORD", "New Password", &[])),
            PhpValue::str(""),
            false,
            Some(&ctx.t.t("SilverStripe\\Security\\Member.CONFIRMNEWPASSWORD", "Confirm New Password", &[])),
        );
        // Security/changepassword?h=XXX redirects to Security/changepassword without GET parameter to avoid
        // potential HTTP referer leakage. In this case, a user is not logged in, and no 'old password' is needed.
        if ctx.current_user.is_some() {
            field.set_require_existing_password(true);
            field.current_user = check_password;
        }
        field.set_is_on_member_form(true);
        FieldList::new(vec![rc(field)])
    }

    /// ChangePasswordForm::getFormActions()
    fn get_form_actions(ctx: &mut FormContext) -> FieldList {
        FieldList::new(vec![rc(FormAction::new(
            "doChangePassword",
            &ctx.t.t("SilverStripe\\Security\\Member.BUTTONCHANGEPASSWORD", "Change Password", &[]),
        ))])
    }
}
