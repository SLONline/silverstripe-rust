//! `SilverStripe\Security\CMSSecurity` – the CMS re-login dialog (`CMSSecurity//$Action/$ID/$OtherID`): login() with
//! the CMSMemberLoginForm of the member named by `tempid`, the CMSLoginHandler's doLogin() and success(), which
//! hands the new SecurityID and TempID back to the CMS window.
//!
//! With it `SilverStripe\Security\MemberAuthenticator\CMSMemberAuthenticator`, `CMSLoginHandler` and
//! `CMSMemberLoginForm`.

use std::collections::HashMap;
use std::rc::Rc;

use super::login_form::{FormContext, LOGIN_FORM};
use super::member_authenticator::member_login_form::{Form0, MemberLoginForm, MEMBER_LOGIN_FORM};
use super::security::{form_ctx, Security};
use sea_query::ExprTrait;
use super::{authenticate, Member};
use crate::control::{is_site_url, join_links, urlencode, RequestContext, Response};
use crate::core::convert::{raw2att, raw2js};
use crate::forms::checkbox_field::CheckboxField;
use crate::forms::field_list::FieldList;
use crate::forms::form::{FormView, FORM};
use crate::forms::form_action::FormAction;
use crate::forms::form_field::rc;
use crate::forms::form_request_handler::{self as frh, redirect, FormRequestHandler};
use crate::forms::hidden_field::HiddenField;
use crate::forms::literal_field::LiteralField;
use crate::forms::password_field::PasswordField;
use crate::forms::validation::CAST_TEXT;
use crate::orm::get_str;
use crate::php_serialize::PhpValue;
use crate::security::remember::token_expiry_days;
use crate::view::globals::SiteGlobals;
use crate::view::render::{Globals, Renderer};
use crate::view::value::{Value, ViewData};

/// PHP class name `SilverStripe\Security\CMSSecurity`.
pub const CMS_SECURITY: &str = "SilverStripe\\Security\\CMSSecurity";
/// PHP class name `SilverStripe\Security\MemberAuthenticator\CMSMemberAuthenticator`.
pub const CMS_MEMBER_AUTHENTICATOR: &str = "SilverStripe\\Security\\MemberAuthenticator\\CMSMemberAuthenticator";
/// PHP class name `SilverStripe\Security\MemberAuthenticator\CMSMemberLoginForm`.
pub const CMS_MEMBER_LOGIN_FORM: &str = "SilverStripe\\Security\\MemberAuthenticator\\CMSMemberLoginForm";
const FORM_CLASSES: &[&str] = &[CMS_MEMBER_LOGIN_FORM, MEMBER_LOGIN_FORM, LOGIN_FORM, FORM];
/// CMSSecurity.allowed_actions merged with Security.allowed_actions
pub const ALLOWED_ACTIONS: &[&str] = &["login", "success"];
/// CMSSecurity.reauth_enabled
pub const REAUTH_ENABLED: bool = true;
/// CMSSecurity::Link(): `CMSSecurity/<action>` under the base URL
pub fn link(action: &str) -> String {
    join_links(&["/CMSSecurity", action])
}
/// the CMSLoginHandler's Link(): `Security::Link('login')` joined with the authenticator name
const LOGIN_HANDLER_LINK: &str = "/CMSSecurity/login/cms";

/// CMSMemberLoginForm::getFormFields()
fn get_form_fields(ctx: &mut FormContext, this: &Form0) -> FieldList {
    let tempid = ctx.req.request_var("tempid").map(PhpValue::Str).unwrap_or(PhpValue::Null);
    let fields = FieldList::new(vec![
        rc(HiddenField::new("AuthenticationMethod", None, PhpValue::str(this.authenticator_class.as_str()))),
        rc(HiddenField::new("tempid", None, tempid)),
        rc(PasswordField::new("Password", Some(PhpValue::Str(ctx.t.t("SilverStripe\\Security\\Member.PASSWORD", "Password", &[]))), PhpValue::Null)),
    ]);
    // Security.autologin_enabled: the Remember field after Password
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
    fields
}

/// CMSMemberLoginForm::getFormActions()
fn get_form_actions(ctx: &mut FormContext, _this: &Form0) -> FieldList {
    // getExternalLink('logout'): Security::singleton()->Link('logout')
    let mut logout_link = "/Security/logout".to_string();
    if let Some(back) = ctx.req.request_var("BackURL").filter(|b| !b.is_empty()) {
        logout_link = join_links(&[&logout_link, &format!("?BackURL={}", urlencode(&back))]);
    }
    let login = rc(FormAction::new("doLogin", &ctx.t.t(&format!("{CMS_MEMBER_LOGIN_FORM}.BUTTONLOGIN"), "Let me back in", &[])));
    login.borrow_mut().base_mut().add_extra_class("btn-primary");
    FieldList::new(vec![
        login,
        rc(LiteralField::new(
            "doLogout",
            &format!(
                "<a class=\"btn btn-secondary\" href=\"{}\" target=\"_top\">{}</a>",
                raw2att(&logout_link),
                ctx.t.t(&format!("{CMS_MEMBER_LOGIN_FORM}.BUTTONLOGOUT"), "Log out", &[])
            ),
        )),
        rc(LiteralField::new(
            "forgotPassword",
            &format!(
                "<a href=\"{}\" class=\"cms-security__container__form__forgotPassword btn btn-secondary\" target=\"_top\">{}</a>",
                "/Security/lostpassword",
                ctx.t.t(&format!("{CMS_MEMBER_LOGIN_FORM}.BUTTONFORGOTPASSWORD"), "Forgot password", &[])
            ),
        )),
    ])
}

/// CMSMemberLoginForm::__construct()
pub fn cms_member_login_form(ctx: &mut FormContext) -> MemberLoginForm {
    let form = MemberLoginForm::construct(ctx, FORM_CLASSES, LOGIN_HANDLER_LINK, CMS_MEMBER_AUTHENTICATOR, "LoginForm", None, None, true, get_form_fields, get_form_actions);
    form.form.add_extra_class("form--no-dividers");
    form
}

/// CMSMemberLoginForm::getAuthenticatorName()
pub fn authenticator_name(ctx: &FormContext) -> String {
    ctx.t.t(&format!("{CMS_MEMBER_LOGIN_FORM}.AUTHENTICATORNAME"), "CMS Member Login Form", &[])
}

/// the scope of CMSSecurity_login / CMSSecurity_success: the controller customised with the fragments
struct CmsSecurityPage {
    title: String,
    form: Value,
    content: Option<String>,
    message_type: String,
}

impl ViewData for CmsSecurityPage {
    fn lookup(&self, name: &str, _args: &[Value], _r: &Renderer) -> Option<Value> {
        Some(match name {
            "title" => Value::text(self.title.as_str()),
            "form" => self.form.clone(),
            "content" | "message" => match &self.content {
                Some(c) => Value::html(c.as_str()),
                None => Value::Null,
            },
            "messagetype" => Value::text(self.message_type.as_str()),
            // CMSSecurity::getIsloggedIn() is answered by the caller's globals
            _ => return None,
        })
    }
}

/// `$CurrentMember` with the fields the success template reads
struct CurrentMember {
    temp_id_hash: Option<String>,
}

impl ViewData for CurrentMember {
    /// a template step: the Member's database fields only as they are spelled
    fn lookup_as(&self, name: &str, orig: &str, args: &[Value], r: &Renderer) -> Option<Value> {
        if !crate::orm::template_field_methods::template_finds_field(crate::security::member::CLASS, name, orig) {
            return None;
        }
        self.lookup(name, args, r)
    }

    fn lookup(&self, name: &str, _args: &[Value], _r: &Renderer) -> Option<Value> {
        match name {
            "tempidhash" => Some(Value::opt_varchar(&self.temp_id_hash)),
            _ => None,
        }
    }
}

/// the site's globals plus `$SecurityID` and `$CurrentMember`
struct CmsGlobals {
    site: SiteGlobals,
    security_id: String,
    current_member: Value,
    is_logged_in: bool,
}

impl Globals for CmsGlobals {
    fn global(&self, name: &str, args: &[Value], r: &Renderer) -> Option<Value> {
        match name {
            "securityid" => Some(Value::text(self.security_id.as_str())),
            "currentmember" | "currentuser" => Some(self.current_member.clone()),
            "isloggedin" => Some(Value::Bool(self.is_logged_in)),
            _ => self.site.global(name, args, r),
        }
    }
}

/// Security::init() headers of a CMSSecurity response
fn html_response(status: u16, body: String, cacheable: bool) -> Response {
    let mut headers = vec![
        ("content-type", "text/html; charset=utf-8".into()),
        ("x-frame-options", "SAMEORIGIN".into()),
        ("x-robots-tag", "noindex, nofollow".into()),
    ];
    if cacheable {
        headers.push(("cache-control", "no-cache, must-revalidate".into()));
    }
    Response { status, headers, body }
}

/// the page with a message and a script that sends the top window to `url`
fn top_redirect_page(message: &str, url_js: &str) -> String {
    format!("<!DOCTYPE html>\n<html><body>\n{message}\n<script>\nsetTimeout(function(){{top.location.href = \"{url_js}\";}}, 0);\n</script>\n</body></html>")
}

impl Security<'_> {
    /// Route `/CMSSecurity/...`; None = not handled here (404)
    pub fn handle_cms(&mut self, action: &str, rest: &[&str]) -> Option<Response> {
        let post = self.req.is_post();
        match (action.to_ascii_lowercase().as_str(), rest) {
            ("login", []) | ("login", ["cms"]) => Some(self.cms_login()),
            ("login", ["cms", f]) if f.eq_ignore_ascii_case("LoginForm") && post => Some(self.cms_do_login()),
            ("success", _) => Some(self.cms_success()),
            _ => None,
        }
    }

    /// CMSSecurity::getTargetMember(): the member of the `tempid` request var
    fn cms_target_member(&self) -> Option<Member> {
        let tempid = self.req.request_var("tempid").filter(|t| !t.is_empty())?;
        Member::member_from_tempid(self.store, &tempid)
    }

    /// CMSSecurity::redirectToExternalLogin()
    fn cms_redirect_to_external_login(&self) -> Response {
        let login_url = "/Security/login";
        let message = self.engine.i18n.t(
            &format!("{CMS_SECURITY}.INVALIDUSER"),
            "<p>Invalid user. <a target=\"_top\" href=\"{link}\">Please re-authenticate here</a> to continue.</p>",
            &[("link", raw2att(login_url))],
        );
        html_response(200, top_redirect_page(&message, &raw2js(login_url)), true)
    }

    /// CMSSecurity::getSessionMessage(): Security's session message, else LOGIN_MESSAGE
    fn cms_session_message(&mut self) -> (String, String) {
        let message = self.auth.session.get_str("Security.Message.message").filter(|m| !m.is_empty());
        let ty = self.auth.session.get_str("Security.Message.type").unwrap_or_default();
        self.auth.session.clear("Security.Message");
        match message {
            Some(m) => (format!("<p class=\"message {}\">{}</p>", crate::view::value::raw2xml(&ty), crate::view::value::raw2xml(&m)), ty),
            None => (self.engine.i18n.t(&format!("{CMS_SECURITY}.LOGIN_MESSAGE"), "<p>Your session has timed out due to inactivity</p>", &[]), String::new()),
        }
    }

    fn cms_render(&self, action: &str, page: CmsSecurityPage) -> String {
        let ctx = RequestContext {
            scheme: self.req.scheme().into(),
            host: self.req.host.clone(),
            url: self.req.path.trim_start_matches('/').to_string(),
            query: self.req.query.clone(),
        };
        let item = Value::Obj(Rc::new(page));
        let temp_id_hash = self.auth.member.as_ref().and_then(|m| {
            let q = sea_query::Query::select()
                .column(sea_query::Alias::new("TempIDHash"))
                .from(sea_query::Alias::new("Member"))
                .and_where(sea_query::Expr::col(sea_query::Alias::new("ID")).eq(m.id))
                .to_owned();
            self.store.rows(&q).first().and_then(|r| get_str(r, "TempIDHash"))
        });
        let current_member = match &self.auth.member {
            Some(_) => Value::Obj(Rc::new(CurrentMember { temp_id_hash })),
            None => Value::Null,
        };
        let globals = CmsGlobals {
            site: SiteGlobals { controller: item.clone(), viewer: self.auth.member.clone(), env_type: self.env_type.to_string() },
            security_id: self.auth.session.get_str("SecurityID").unwrap_or_default(),
            current_member,
            is_logged_in: self.auth.member.is_some(),
        };
        // the DataStore that DataLists of the templates query ($List)
        let _store = self.store.enter();
        let r = Renderer::new(self.engine, &ctx, &globals);
        // CMSSecurity::init(): the admin client bundle
        {
            let mut req = r.requirements.borrow_mut();
            req.javascript("silverstripe/admin: client/dist/js/vendor.js");
            req.css("silverstripe/admin: client/dist/styles/bundle.css", None);
        }
        // Security::getTemplatesFor($action)
        let a = format!("{CMS_SECURITY}_{action}");
        let b = format!("SilverStripe\\Security\\Security_{action}");
        let c = format!("Security_{action}");
        match self.engine.find_template(&[&a, &b, &c, "Security", "Page", "BlankPage"], None) {
            Some(t) => r.process(&t, item, HashMap::new()),
            None => String::new(),
        }
    }

    /// CMSSecurity::login(): preLogin() (the target member), then the CMSLoginHandler's login form
    fn cms_login(&mut self) -> Response {
        if self.cms_target_member().is_none() {
            return self.cms_redirect_to_external_login();
        }
        let form = cms_member_login_form(&mut form_ctx!(self)).form;
        // Form::forTemplate() -> clearMessage() -> clearFormState()
        form.clear_form_state(&mut self.auth.session);
        let (message, message_type) = self.cms_session_message();
        let title = self.engine.i18n.t("SilverStripe\\Security\\Security.LOGIN", "Log in", &[]);
        let page = CmsSecurityPage { title, form: Value::Obj(Rc::new(FormView(form))), content: Some(message), message_type };
        let body = self.cms_render("login", page);
        html_response(200, body, false)
    }

    /// LoginHandler::doLogin() of the CMSLoginHandler with CMSMemberAuthenticator::authenticateMember()
    fn cms_do_login(&mut self) -> Response {
        if self.cms_target_member().is_none() {
            return self.cms_redirect_to_external_login();
        }
        let form = cms_member_login_form(&mut form_ctx!(self));
        let handler = FormRequestHandler::new(form.form.clone());
        let (ctx, globals) = self.renderer_parts();
        // the DataStore that DataLists of the templates query ($List)
        let _store = self.store.enter();
        let r = Renderer::new(self.engine, &ctx, &globals);
        let submission = match handler.http_submission(self.req, &mut self.auth.session, &self.engine.i18n, Some(&r)) {
            Ok(s) => s,
            Err(r) => return r,
        };
        if submission.func_name.as_deref() != Some("doLogin") {
            return frh::http_error(404, "Could not find a suitable form-action callback function");
        }
        let data = submission.vars;
        // CMSMemberAuthenticator::authenticateMember(): the e-mail of the tempid's member
        let tempid = data.get("tempid").map(|v| v.to_php_string()).unwrap_or_default();
        let mut email = data.get("Email").map(|v| v.to_php_string()).unwrap_or_default();
        if !tempid.is_empty() {
            if let Some(m) = Member::member_from_tempid(self.store, &tempid) {
                email = m.email.clone().unwrap_or_default();
            }
        }
        let password = data.get("Password").map(|v| v.to_php_string()).unwrap_or_default();
        match authenticate(self.store, &email, &password, self.req) {
            Ok(member) => {
                let remember = data.has_key("Remember");
                self.auth.session.clear("BackURL");
                self.auth.log_in(self.store, member, remember, self.req);
                // CMSLoginHandler::redirectAfterSuccessfulLogin()
                if self.auth.member.as_ref().is_some_and(|m| m.is_password_expired()) {
                    return self.cms_redirect_to_change_password();
                }
                redirect(self.req, &link("success"))
            }
            Err(msg) => {
                form.form.session_message(&mut self.auth.session, &msg, "bad", CAST_TEXT);
                if data.has_key("Email") {
                    let remember = data.has_key("Remember");
                    self.auth.session.set("SessionForms.MemberLoginForm.Email", data.get("Email").cloned().unwrap_or(PhpValue::Null));
                    self.auth.session.set("SessionForms.MemberLoginForm.Remember", PhpValue::Bool(remember));
                }
                handler.redirect_back_to_form(self.req)
            }
        }
    }

    /// CMSLoginHandler::redirectToChangePassword(): the change password form's message and a page that sends the
    /// top window to it
    fn cms_redirect_to_change_password(&mut self) -> Response {
        let back = self.back_url();
        let cp = super::member_authenticator::change_password_form::ChangePasswordForm::new(
            &mut form_ctx!(self),
            LOGIN_HANDLER_LINK,
            "ChangePasswordForm",
            back,
            None,
        );
        let message = self.engine.i18n.t("SilverStripe\\Security\\Member.PASSWORDEXPIRED", "Your password has expired. Please choose a new one.", &[]);
        cp.form.session_message(&mut self.auth.session, &message, "good", CAST_TEXT);
        let url = frh::add_back_url_param(self.req, "/Security/changepassword");
        let message = self.engine.i18n.t(
            "SilverStripe\\Security\\CMSMemberLoginForm.PASSWORDEXPIRED",
            "<p>Your password has expired. <a target=\"_top\" href=\"{link}\">Please choose a new one.</a></p>",
            &[("link", raw2att(&url))],
        );
        Response { status: 200, headers: vec![("content-type", "text/html; charset=utf-8".into())], body: top_redirect_page(&message, &raw2js(&url)) }
    }

    /// CMSSecurity::success()
    fn cms_success(&mut self) -> Response {
        if self.auth.member.is_none() {
            return self.cms_redirect_to_external_login();
        }
        let absolute_base = format!("{}://{}", self.req.scheme(), self.req.host);
        let back_urls = [
            self.req.request_var("BackURL"),
            self.auth.session.get_str("BackURL"),
            // Director::absoluteURL(AdminRootController.url_base)
            Some(format!("{absolute_base}/admin")),
        ];
        let mut back_url = String::new();
        for b in back_urls.into_iter() {
            back_url = b.unwrap_or_default();
            if !back_url.is_empty() && is_site_url(&back_url, &self.req.host) {
                break;
            }
        }
        let content = self.engine.i18n.t(
            &format!("{CMS_SECURITY}.SUCCESSCONTENT"),
            "<p>Login success. If you are not automatically redirected <a target=\"_top\" href=\"{link}\">click here</a></p>",
            &[("link", raw2att(&back_url))],
        );
        let title = self.engine.i18n.t(&format!("{CMS_SECURITY}.SUCCESS"), "Success", &[]);
        let page = CmsSecurityPage { title, form: Value::Null, content: Some(content), message_type: String::new() };
        let body = self.cms_render("success", page);
        html_response(200, body, true)
    }
}

