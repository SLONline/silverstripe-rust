//! SilverStripe\Control\Middleware\ConfirmationMiddleware – requests matching a rule are redirected to a
//! confirmation form (Confirmation\Storage keeps the items and the original request) unless bypassed

pub mod ajax_bypass;
pub mod environment_bypass;
pub mod get_parameter;
pub mod http_method_bypass;
pub mod path_aware;
pub mod url;
pub mod url_path_startswith;
pub mod url_path_startswith_case_insensitive;

use super::request_url_with_query;
use crate::control::request::HttpRequest;
use crate::control::session::Session;
use crate::control::{join_links, urlencode, Response};
use crate::security::confirmation::item::Item;
use crate::security::confirmation::storage::Storage;
use crate::view::i18n::Translator;

/// ConfirmationMiddleware\Rule
pub trait Rule {
    /// getRequestConfirmationItem(): the item to confirm when the rule matches the request
    fn get_request_confirmation_item(&self, request: &HttpRequest, t: &Translator) -> Option<Item>;
}

/// ConfirmationMiddleware\Bypass
pub trait Bypass {
    /// checkRequestForBypass()
    fn check_request_for_bypass(&self, request: &HttpRequest, env_type: &str) -> bool;
}

/// What the middlewares read from the request and the application
pub struct ConfirmationRequest<'a> {
    /// The raw request.
    pub req: &'a HttpRequest,
    /// The session (confirmation storage).
    pub session: &'a mut Session,
    /// The translator for the confirmation items' texts.
    pub t: &'a Translator,
    /// Director::get_environment_type()
    pub env_type: &'a str,
    /// Security::getCurrentUser() is set
    pub logged_in: bool,
}

/// The middleware's answer: its own response, or `$delegate($request)`
pub enum Outcome {
    /// Return this response.
    Respond(Response),
    /// Pass the request on to the next handler.
    Delegate,
}

/// `SilverStripe\Control\Middleware\ConfirmationMiddleware`: asks for confirmation of requests matching its rules.
pub struct ConfirmationMiddleware {
    /// `$confirmationId`: the confirmation storage id.
    pub confirmation_id: String,
    /// `$confirmationFormUrl`: the URL of the confirmation form.
    pub confirmation_form_url: String,
    /// `$rules`: the rules that require confirmation.
    pub rules: Vec<Box<dyn Rule>>,
    /// `$bypasses`: the bypasses that skip confirmation.
    pub bypasses: Vec<Box<dyn Bypass>>,
    /// Director::baseURL()
    decline_url: String,
}

impl ConfirmationMiddleware {
    /// ConfirmationMiddleware::__construct(...$rules)
    pub fn new(rules: Vec<Box<dyn Rule>>) -> Self {
        ConfirmationMiddleware {
            confirmation_id: "middleware".into(),
            confirmation_form_url: "/dev/confirm".into(),
            rules,
            bypasses: vec![],
            decline_url: "/".into(),
        }
    }

    /// ConfirmationMiddleware::getConfirmationUrl()
    fn get_confirmation_url(&self, storage_id: &str) -> String {
        let mut url = self.confirmation_form_url.clone();
        if url.starts_with('/') {
            url = join_links(&["/", &url]);
        }
        join_links(&[&url, &urlencode(storage_id)])
    }

    /// ConfirmationMiddleware::generateDeclineUrlForRequest()
    fn generate_decline_url_for_request(&self) -> String {
        self.decline_url.clone()
    }

    /// `setDeclineUrl()`.
    pub fn set_decline_url(&mut self, url: &str) {
        self.decline_url = url.into();
    }

    /// ConfirmationMiddleware::canBypass()
    pub fn can_bypass(&self, ctx: &ConfirmationRequest) -> bool {
        self.bypasses.iter().any(|b| b.check_request_for_bypass(ctx.req, ctx.env_type))
    }

    /// ConfirmationMiddleware::getConfirmationItems()
    pub fn get_confirmation_items(&self, ctx: &ConfirmationRequest) -> Vec<Item> {
        self.rules.iter().filter_map(|r| r.get_request_confirmation_item(ctx.req, ctx.t)).collect()
    }

    /// ConfirmationMiddleware::buildConfirmationRedirect(): fresh storage with the items and the
    /// request, then a redirect to the confirmation form
    fn build_confirmation_redirect(&self, req: &HttpRequest, storage: &mut Storage, items: &[Item]) -> Response {
        storage.cleanup();
        for item in items {
            storage.put_item(item);
        }
        storage.set_success_request(&request_url_with_query(req), &req.method.to_uppercase(), &req.post_vars());
        storage.set_failure_url(&self.generate_decline_url_for_request());
        redirect_response(&self.get_confirmation_url(&self.confirmation_id))
    }

    /// ConfirmationMiddleware::processItems(); `confirmed_effect` is confirmedEffect() of the concrete
    /// middleware (none in ConfirmationMiddleware itself)
    pub fn process_items(&self, ctx: &mut ConfirmationRequest, items: Vec<Item>, confirmed_effect: &dyn Fn(&HttpRequest) -> Option<Response>) -> Outcome {
        let req = ctx.req;
        let mut storage = Storage::new(ctx.session, &self.confirmation_id, false);
        if storage.get_items().is_empty() {
            return Outcome::Respond(self.build_confirmation_redirect(req, &mut storage, &items));
        }
        let confirmed = if storage.get_http_method().as_deref() == Some("POST") {
            let post = req.post_vars_array();
            let csrf = storage.get_csrf_token();
            storage.confirm(&post) && post.get(&csrf).is_some()
        } else {
            storage.check(&items)
        };
        if !confirmed {
            return Outcome::Respond(self.build_confirmation_redirect(req, &mut storage, &items));
        }
        if let Some(response) = confirmed_effect(req) {
            return Outcome::Respond(response);
        }
        storage.cleanup();
        Outcome::Delegate
    }

    /// ConfirmationMiddleware::confirmedEffect(): nothing by default
    pub fn confirmed_effect(_request: &HttpRequest) -> Option<Response> {
        None
    }

    /// ConfirmationMiddleware::process(); `process_items` is processItems() of the concrete middleware
    pub fn process(&self, ctx: &mut ConfirmationRequest, process_items: &dyn Fn(&mut ConfirmationRequest, Vec<Item>) -> Outcome) -> Outcome {
        if self.can_bypass(ctx) {
            return Outcome::Delegate;
        }
        let items = self.get_confirmation_items(ctx);
        if items.is_empty() {
            return Outcome::Delegate;
        }
        process_items(ctx, items)
    }
}

/// HTTPResponse::redirect($url) (302, the URL as given)
pub fn redirect_response(url: &str) -> Response {
    Response {
        status: 302,
        headers: vec![
            ("content-type", "text/html; charset=utf-8".into()),
            ("location", url.to_string()),
            ("cache-control", "no-cache, no-store, must-revalidate".into()),
        ],
        body: String::new(),
    }
}
