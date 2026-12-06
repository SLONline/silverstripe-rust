//! The request state the /dev controllers (DevelopmentAdmin, TaskRunner, DevConfirmationController) work
//! with: Controller::curr()'s request and session, Security::getCurrentUser(), the ORM and the templates

use std::collections::HashMap;
use crate::control::request::HttpRequest;
use crate::control::session::Session;
use crate::control::{join_links, parse_query, RequestContext, Response};
use crate::dev::debug_view::DebugView;
use crate::orm::DataStore;
use crate::view::globals::SiteGlobals;
use crate::view::render::Renderer;
use crate::view::value::Value;
use crate::view::Engine;

/// The request a /dev controller handles, with what it needs to answer it
pub struct DevRequest<'a> {
    /// the ORM; its viewer is the current member
    pub store: &'a DataStore,
    /// the HTTP request
    pub req: &'a HttpRequest,
    /// the request's session
    pub session: &'a mut Session,
    /// the site's templates (framework/templates for the /dev pages)
    pub engine: &'a Engine,
    /// Director::get_environment_type()
    pub env_type: &'a str,
}

/// What a /dev controller answers
pub enum DevResult {
    /// a response to send
    Response(Response),
    /// Security::permissionFailure()
    PermissionFailure,
    /// httpError(404)
    NotFound,
    /// output echoed before the 404 response (a command matched on a parent path of the URL)
    NotFoundAfter(String),
}

impl DevRequest<'_> {
    /// Director::isDev()
    pub fn is_dev(&self) -> bool {
        self.env_type == "dev"
    }

    /// Permission::check($codes) for the current member
    pub fn check(&self, codes: &[&str]) -> bool {
        self.store.viewer.as_ref().is_some_and(|m| m.check(codes))
    }

    /// HTTPRequest::getURL()
    pub fn url(&self) -> String {
        crate::control::middleware::request_url(self.req)
    }

    /// Director::absoluteBaseURL() without the trailing slash
    pub fn absolute_base_url(&self) -> String {
        format!("{}://{}", self.req.scheme(), self.req.host)
    }

    /// The DebugView of this request (method, URI and base URL)
    pub fn debug_view(&self) -> DebugView<'_> {
        let uri = match self.req.query.as_deref() {
            Some(q) => format!("{}?{q}", self.req.path),
            None => self.req.path.clone(),
        };
        DebugView { engine: self.engine, request_method: self.req.method.to_uppercase(), request_uri: uri, absolute_base_url: self.absolute_base_url() }
    }

    /// VersionedStateExtension::updateLink(): `?stage=Stage` while DevelopmentAdmin reads the draft site
    pub fn update_link(&self, link: String) -> String {
        if let Some((_, q)) = link.split_once('?') {
            if parse_query(q).iter().any(|(k, v)| (k == "stage" && (v.eq_ignore_ascii_case("stage") || v.eq_ignore_ascii_case("live"))) || (k == "archiveDate" && !v.is_empty())) {
                return link;
            }
        }
        join_links(&[&link, "?stage=Stage"])
    }

    /// The request context the templates are rendered with
    pub fn request_context(&self) -> RequestContext {
        RequestContext { scheme: self.req.scheme().into(), host: self.req.host.clone(), url: self.url(), query: self.req.query.clone() }
    }

    /// ModelData::renderWith($template, $data): `item` is the customised scope
    pub fn render_with(&self, template: &str, item: Value) -> String {
        let ctx = self.request_context();
        let globals = SiteGlobals { controller: item.clone(), viewer: self.store.viewer.clone(), env_type: self.env_type.to_string() };
        // the DataStore that DataLists of the templates query ($List)
        let _store = self.store.enter();
        let r = Renderer::new(self.engine, &ctx, &globals);
        match self.engine.find_template(&[template], None) {
            Some(t) => r.process(&t, item, HashMap::new()),
            None => String::new(),
        }
    }
}

/// A 200 HTML response with the default cache state (HTTPCacheControlMiddleware + the controller's ETag)
pub fn html_response(body: String) -> Response {
    use md5::{Digest, Md5};
    let etag = format!("\"{}\"", Md5::digest(body.as_bytes()).iter().map(|b| format!("{b:02x}")).collect::<String>());
    Response {
        status: 200,
        headers: vec![
            ("content-type", "text/html; charset=utf-8".into()),
            ("vary", "X-Forwarded-Protocol".into()),
            ("cache-control", "no-cache, must-revalidate".into()),
            ("etag", etag),
        ],
        body,
    }
}

/// `DBField::create_field('HTMLText', $s)` that is `$Default`-like: a string that exists unless empty
pub struct DbString(pub String);

impl crate::view::value::ViewData for DbString {
    fn lookup(&self, _name: &str, _args: &[Value], _r: &Renderer) -> Option<Value> {
        None
    }
    fn for_template(&self, _r: &Renderer) -> String {
        crate::view::dbfield::raw2xml(&self.0)
    }
    fn exists(&self) -> bool {
        !self.0.is_empty()
    }
}
