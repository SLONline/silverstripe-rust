//! `SilverStripe\Security\LoginForm` – the abstract base of the authenticator login forms, and the request state
//! the Security forms are built from.

use std::rc::Rc;

use super::{security_token, Member};
use crate::control::join_links;
use crate::control::request::HttpRequest;
use crate::control::session::Session;
use crate::forms::form::{Form, SecurityToken};
use crate::php_serialize::PhpValue;
use crate::view::i18n::Translator;

/// PHP class name `SilverStripe\Security\LoginForm`.
pub const LOGIN_FORM: &str = "SilverStripe\\Security\\LoginForm";

/// What a Security form reads from the request: Controller::curr()->getRequest(), its session,
/// Security::getCurrentUser() and i18n
pub struct FormContext<'a> {
    /// The current request.
    pub req: &'a HttpRequest,
    /// The request's session.
    pub session: &'a mut Session,
    /// `Security::getCurrentUser()`
    pub current_user: Option<Rc<Member>>,
    /// The translator for `_t()`.
    pub t: &'a Translator,
}

impl FormContext<'_> {
    /// SecurityToken::inst()
    pub fn security_token(&mut self) -> SecurityToken {
        SecurityToken { name: "SecurityID".into(), value: security_token(self.session) }
    }

    /// Security::logout_url(): `SecurityToken::inst()->addToUrl('/Security/logout')`
    pub fn logout_url(&mut self) -> String {
        let token = self.security_token();
        join_links(&["/Security/logout", &format!("?{}={}", token.name, token.value)])
    }
}

/// LoginForm::setAuthenticatorClass(): sets the value of the AuthenticationMethod field
pub fn set_authenticator_class(form: &Form, class: &str) {
    if let Some(field) = form.fields().data_field_by_name("AuthenticationMethod") {
        field.borrow_mut().set_value(PhpValue::str(class));
    }
}
