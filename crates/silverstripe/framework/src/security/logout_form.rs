//! `SilverStripe\Security\LogoutForm` – the "Log out" confirmation form of LogoutHandler.

use std::rc::Rc;

use super::login_form::FormContext;
use crate::control::is_site_url;
use crate::forms::field_list::FieldList;
use crate::forms::form::{self, Form, FORM};
use crate::forms::form_action::FormAction;
use crate::forms::form_field::rc;
use crate::forms::hidden_field::HiddenField;
use crate::php_serialize::PhpValue;

/// PHP class name `SilverStripe\Security\LogoutForm`.
pub const LOGOUT_FORM: &str = "SilverStripe\\Security\\LogoutForm";
const CLASSES: &[&str] = &[LOGOUT_FORM, FORM];

/// `LogoutForm`: the form that logs the current member out.
pub struct LogoutForm {
    /// The underlying framework form.
    pub form: Rc<Form>,
}

impl LogoutForm {
    /// LogoutForm::__construct($controller, $name = 'Form'); `controller_link` = LogoutHandler::Link()
    pub fn new(ctx: &mut FormContext, controller_link: &str, name: Option<&str>) -> LogoutForm {
        let fields = Self::get_form_fields(ctx);
        let actions = Self::get_form_actions(ctx);
        let token = ctx.security_token();
        let form = Form::new(CLASSES, name.unwrap_or(form::DEFAULT_NAME), Some(fields), Some(actions), None, None);
        form.set_controller_link(Some(controller_link));
        form.restore_form_state(ctx.session);
        // the token is set after restoreFormState() in Form::__construct()
        form.enable_security_token(token);
        form.set_form_action(&ctx.logout_url());
        LogoutForm { form }
    }

    /// LogoutForm::getFormFields()
    fn get_form_fields(ctx: &FormContext) -> FieldList {
        let req = ctx.req;
        // $controller->getBackURL() ?: $controller->getReturnReferer()
        let back = req
            .request_var("BackURL")
            .filter(|u| !u.is_empty() && is_site_url(u, &req.host))
            .or_else(|| req.header("referer").map(str::to_string).filter(|u| !u.is_empty() && is_site_url(u, &req.host)));
        // Protect against infinite redirection back to the logout URL after logging out
        let url = req.path.trim_start_matches('/').to_string();
        let back = match back {
            Some(b) if make_relative(&b, &req.host) != url => b,
            _ => "/".to_string(),
        };
        FieldList::new(vec![rc(HiddenField::new("BackURL", Some(PhpValue::str("BackURL")), PhpValue::Str(back)))])
    }

    /// LogoutForm::getFormActions()
    fn get_form_actions(ctx: &FormContext) -> FieldList {
        FieldList::new(vec![rc(FormAction::new("doLogout", &ctx.t.t("SilverStripe\\Security\\Member.BUTTONLOGOUT", "Log out", &[])))])
    }
}

/// Director::makeRelative() for a URL of this site (scheme + host and leading slashes removed)
pub fn make_relative(url: &str, host: &str) -> String {
    let rest = url
        .strip_prefix("http://")
        .or_else(|| url.strip_prefix("https://"))
        .and_then(|r| r.strip_prefix(host))
        .unwrap_or(url);
    rest.trim_start_matches('/').to_string()
}
