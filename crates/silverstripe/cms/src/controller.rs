//! `SilverStripe\CMS\Controllers\ModelAsController` – ModelAsController / RootURLController / ContentController / ErrorPage::response_for.

use std::collections::HashMap;
use std::rc::Rc;

use md5::{Digest, Md5};

use mysql::PooledConn;

use super::extensions::ErrorBody;
use super::controllers::content_controller::{ContentController, InitResult};
use super::controllers::model_as_controller::ModelAsController;
use super::controllers::old_page_redirector::OldPageRedirector;
use super::controllers::root_url_controller::RootURLController;
use super::model::redirector_page_controller::{RedirectorAction, RedirectorPageController};
use super::model::{SiteTree, SiteTreeStore, HOMEPAGE_LINK};
use framework::orm::DataStore;
use framework::php_serialize::PhpValue;
use framework::view::value::Value;
use siteconfig::SiteConfigStore;
use super::view::{ControllerData, PageData, ReqState, SiteGlobals};
use framework::control::request::HttpRequest;
use framework::security::login::SecurityCtx;
use framework::security::Auth;
use framework::control::{absolute_url, build_query, join_links, parse_query, urlencode, RequestContext};
use framework::view::render::Renderer;
use framework::view::Engine;

/// App-wide settings of the frontend controllers.
pub struct AppConfig {
    /// The `<meta name="generator">` content (SiteTree.meta_generator); empty for none.
    pub generator: String,
    /// The environment type (dev, test or live).
    pub env_type: String,
}

pub use framework::control::Response;

trait RedirectExt {
    fn redirect(location: String) -> Response;
}

impl RedirectExt for Response {
    fn redirect(location: String) -> Response {
        Response {
            status: 301,
            headers: vec![
                ("content-type", "text/html; charset=utf-8".into()),
                ("location", location),
                ("vary", "X-Forwarded-Protocol".into()),
                ("cache-control", "no-cache, no-store, must-revalidate".into()),
            ],
            body: String::new(),
        }
    }
}

/// Shared services for one request
pub struct AppCtx<'a> {
    /// The template engine of the site theme.
    pub engine: &'a Engine,
    /// engine with the login-forms theme set (Security pages)
    pub login_engine: &'a Engine,
    /// engine with LeftAndMain.admin_themes (CMS pages)
    pub admin_engine: &'a Engine,
    /// The app settings.
    pub cfg: &'a AppConfig,
    /// The rate limiter of the Security actions.
    pub rate_limiter: &'a framework::control::rate_limit::RateLimiter,
    /// The directory of the session files.
    pub session_path: std::path::PathBuf,
}

/// Director::handleRequest() with the middleware stack: CanonicalURL, Session, Authentication,
/// LoginSession, then routing (Security controller or ModelAsController).
pub fn handle(req: &HttpRequest, conn: mysql::PooledConn, app: &AppCtx) -> Response {
    // a render exception of an earlier request on this thread is not this request's
    framework::view::render::take_uncaught_exception();
    let res = handle_request(req, conn, app);
    match framework::view::render::take_uncaught_exception() {
        Some(e) => uncaught_exception_response(req, app, &e),
        None => res,
    }
}

/// An uncaught exception (a template's MissingTemplateException …): the live ErrorOutputHandler's response
/// (HTTPOutputHandler: status 500, `text/html;charset=utf-8`), formatted by ErrorPageErrorFormatter – the
/// cached ErrorPage 500 – else DebugViewFriendlyErrorFormatter; an ajax request gets the plain title
pub fn uncaught_exception_response(req: &HttpRequest, app: &AppCtx, exception: &str) -> Response {
    use framework::logging::DebugViewFriendlyErrorFormatter;
    eprintln!("[Emergency] Uncaught {exception}");
    let is_ajax = req.is_ajax();
    let formatter = DebugViewFriendlyErrorFormatter::default();
    let body = crate::extensions::error_page()
        .filter(|_| !is_ajax)
        .and_then(|h| h.format_error(500, &app.engine.base_path))
        .unwrap_or_else(|| {
            let view = framework::dev::debug_view::DebugView {
                engine: app.engine,
                request_method: req.method.to_uppercase(),
                request_uri: match &req.query {
                    Some(q) => format!("{}?{q}", req.path),
                    None => req.path.clone(),
                },
                absolute_base_url: format!("{}://{}", if req.scheme.is_empty() { "http" } else { &req.scheme }, req.host),
            };
            formatter.output(&view, 500, is_ajax, None)
        });
    Response { status: 500, headers: vec![("content-type", "text/html;charset=utf-8".into())], body }
}

fn handle_request(req: &HttpRequest, conn: mysql::PooledConn, app: &AppCtx) -> Response {
    // asset grants are collected per request on this thread
    assets::store::take_grants();
    // HTTPCacheControlMiddleware: a new singleton for each request
    framework::control::http_cache_control_middleware::Middleware::reset();
    let path = req.path.as_str();
    let host = req.host.as_str();
    let query = req.query.as_deref();
    let is_admin = path.split('/').find(|s| !s.is_empty()) == Some(admin::admin_root_controller::URL_BASE);
    // CanonicalURLMiddleware: ForceSSL, ForceWWW and the trailing slash (Controller.add_trailing_slash)
    let canonical = {
        let mut m = framework::control::middleware::canonical_url_middleware::CanonicalURLMiddleware::singleton();
        m.request_uri = Some(match query {
            Some(q) => format!("{path}?{q}"),
            None => path.to_string(),
        });
        m
    };
    let http_request = {
        let mut r = framework::control::http_request_builder::HTTPRequestBuilder::create_from_environment(req);
        r.set_scheme(req.scheme());
        r
    };
    if let Some(redirect) = canonical.get_redirect(&http_request) {
        return canonical_response(redirect);
    }

    // Cookie_Backend of this request: CookieJar with $_COOKIE
    let cookie_headers: Vec<&str> = req.headers.iter().filter(|(k, _)| k.eq_ignore_ascii_case("cookie")).map(|(_, v)| v.as_str()).collect();
    framework::control::cookie::Cookie::set_inst(Box::new(framework::control::cookie_jar::CookieJar::new(
        framework::control::cookie_jar::CookieJar::cookies_from_header(&cookie_headers),
    )));
    let mut store = DataStore::new(conn, app.engine.base_path.clone());
    let mut session = framework::control::session::Session::new(app.session_path.clone());
    // SessionMiddleware: init(); an invalid session ID is an uncaught exception: the error handler prints
    // the live site's ErrorPage 500 outside of an HTTPResponse (PHP's default content type)
    if session.init(req).is_err() {
        let body = crate::extensions::error_page().and_then(|h| h.format_error(500, &store.base_path)).unwrap_or_default();
        return Response { status: 500, headers: vec![("content-type", "text/html;charset=UTF-8".into())], body };
    }
    let mut auth = Auth::authenticate(&store, req, session);
    // Director.Middlewares after AuthenticationMiddleware: BasicAuthMiddleware, PasswordExpirationMiddleware
    if let Some(r) = framework::security::basic_auth_middleware::BasicAuthMiddleware::default().process(&store, req) {
        // CanonicalURLMiddleware::process() after $delegate: a basic auth prompt over http goes to https
        let response = framework::control::http_response::HTTPResponse::from_response(&r);
        let processed = canonical.process_response(&http_request, response);
        if processed.is_redirect() {
            return canonical_response(processed);
        }
        return r;
    }
    if let Some(r) = framework::security::password_expiration_middleware::PasswordExpirationMiddleware::process(req, &mut auth) {
        return r;
    }
    // Kernel::isFlushed(): ScheduledFlushDiscoverer flushes the request after one that scheduled a flush
    // (the Rust server has no manifest cache to flush)
    let kernel_flushed = framework::core::startup::scheduled_flush_discoverer::ScheduledFlushDiscoverer::take_scheduled();
    // URLSpecialsMiddleware: `?flush` and `dev/build` of a non-dev site need an administrator's confirmation
    {
        use framework::control::middleware::confirmation_middleware::{ConfirmationRequest, Outcome};
        use framework::control::middleware::url_specials_middleware::URLSpecialsMiddleware;
        let member = auth.member.clone();
        let check = |codes: &[&str]| member.as_ref().is_some_and(|m| m.check(codes));
        let mut cr = ConfirmationRequest { req, session: &mut auth.session, t: &app.engine.i18n, env_type: &app.cfg.env_type, logged_in: member.is_some() };
        let flushed = Some(kernel_flushed);
        let schedule = framework::core::startup::scheduled_flush_discoverer::ScheduledFlushDiscoverer::schedule_flush;
        if let Outcome::Respond(mut r) = URLSpecialsMiddleware::new().process(&mut cr, &check, flushed, &schedule) {
            framework::control::http_cache_control_middleware::HTTPCacheControlMiddleware::take_forced_disabled();
            // the middleware runs before VersionedHTTPMiddleware: its stage cookie is not set
            auth.session.cookies.retain(|c| !c.starts_with("bypassStaticCache="));
            r.headers.push(("vary", "X-Forwarded-Protocol".into()));
            // SessionMiddleware: save; the confirmation storage's cookies come first
            auth.session.save(req);
            let mut headers: Vec<(&'static str, String)> = framework::control::cookie::Cookie::with_inst(|b| b.take_sent()).into_iter().chain(auth.session.cookies.drain(..)).map(|c| ("set-cookie", c)).collect();
            headers.append(&mut r.headers);
            r.headers = headers;
            return r;
        }
    }
    store.viewer = auth.member.clone();
    // Director::host()
    store.host = Some(host.to_string());
    store.security_id = auth.session.get_str("SecurityID");

    // VersionedHTTPMiddleware
    match versioned::versioned_http_middleware::process(req, auth.member.as_deref(), &mut auth.session.cookies) {
        Some((stage, archive)) => {
            store.stage = stage;
            store.set_archive_mode(archive);
        }
        None => {
            let vars = req.get_vars();
            let qs = if vars.is_empty() { String::new() } else { format!("?{}", build_query(&vars)) };
            return permission_failure(&format!("{}://{host}", req.scheme()), &format!("{}{qs}", if path.is_empty() { "/" } else { path }));
        }
    }

    let segments: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    let mut security: Option<Response> = None;
    if segments.first() == Some(&"Security") {
        // RequestHandlerMiddlewareAdapter RateLimitedSecurityController: the SecurityRateLimitMiddleware
        // service (ExtraKey Security, 10 per minute) around Security
        use framework::control::middleware::rate_limit_middleware::RateLimitMiddleware;
        let mut rate_limit = RateLimitMiddleware::from_service("SecurityRateLimitMiddleware");
        rate_limit.current_user_id = auth.member.as_ref().map(|m| m.id);
        let (mut limiter, go_on) = rate_limit.before(&http_request);
        let res = if !go_on {
            // HTTPResponse_Exception without an ErrorPage for the code
            Some(RateLimitMiddleware::get_error_http_response().output())
        } else {
            let action = segments.get(1).copied().unwrap_or("index");
            let mut ctx = SecurityCtx {
                store: &store,
                req,
                auth: &mut auth,
                // EnablerExtension::beforeCallActionHandler(): SSViewer::set_themes(login_themes)
                engine: if framework::security::login::action_themes(action).is_some() { app.login_engine } else { app.engine },
                env_type: &app.cfg.env_type,
                site_config: Value::Obj(Rc::new(siteconfig::SiteConfigData(store.site_config()))),
            };
            ctx.handle(segments.get(1).copied().unwrap_or("index"), segments.get(2..).unwrap_or(&[]))
        };
        // addHeadersToResponse()
        let mut limit_headers = framework::control::http_response::HTTPResponse::create("");
        RateLimitMiddleware::add_headers_to_response(&mut limit_headers, &mut limiter);
        let limit_headers: Vec<_> = limit_headers.output().headers.into_iter().filter(|(k, _)| k.starts_with("x-ratelimit-") || *k == "retry-after").collect();
        security = res.map(|mut r| {
            r.headers.extend(limit_headers);
            r.headers.push(("vary", "X-Forwarded-Protocol".into()));
            if r.status == 400 {
                // HTTPResponse_Exception (bad SecurityID): no cache headers
            } else if r.header("cache-control").is_some() {
                // a page without a form keeps the default cache state: ETag, private with a session
                r.headers.push(("etag", format!("\"{}\"", Md5::digest(r.body.as_bytes()).iter().map(|b| format!("{b:02x}")).collect::<String>())));
            } else {
                r.headers.push(("cache-control", "no-cache, no-store, must-revalidate".into()));
            }
            r
        });
    }
    // Director rule 'CMSSecurity//$Action/$ID/$OtherID' => CMSSecurity (no rate limit middleware)
    if security.is_none() && segments.first() == Some(&"CMSSecurity") {
        let action = segments.get(1).copied().unwrap_or("index");
        let mut ctx = SecurityCtx {
            store: &store,
            req,
            auth: &mut auth,
            engine: if framework::security::security::action_themes(action).is_some() { app.login_engine } else { app.engine },
            env_type: &app.cfg.env_type,
            site_config: Value::Obj(Rc::new(siteconfig::SiteConfigData(store.site_config()))),
        };
        security = ctx.handle_cms(action, segments.get(2..).unwrap_or(&[])).map(|mut r| {
            r.headers.push(("vary", "X-Forwarded-Protocol".into()));
            if r.status == 302 || r.status == 400 {
            } else if r.header("cache-control").is_some() {
                r.headers.push(("etag", format!("\"{}\"", Md5::digest(r.body.as_bytes()).iter().map(|b| format!("{b:02x}")).collect::<String>())));
            } else if r.header("x-frame-options").is_some() {
                r.headers.push(("cache-control", "no-cache, no-store, must-revalidate".into()));
            }
            r
        });
    }
    // Director rule 'loginsession//$ID' => LoginSessionController (session-manager)
    if security.is_none() && segments.first() == Some(&session_manager::controllers::login_session_controller::URL_SEGMENT) {
        let mut c = session_manager::controllers::login_session_controller::LoginSessionController {
            store: &store,
            req,
            auth: &mut auth,
            engine: app.engine,
            env_type: &app.cfg.env_type,
        };
        security = c.handle(&segments[1..]).map(|mut r| {
            r.headers.push(("vary", "X-Forwarded-Protocol".into()));
            if r.status == 200 && r.header("content-type").is_some_and(|c| c.starts_with("text/html")) {
                r.headers.push(("etag", format!("\"{}\"", Md5::digest(r.body.as_bytes()).iter().map(|b| format!("{b:02x}")).collect::<String>())));
            }
            r
        });
    }
    // Director rule 'assets' => ProtectedFileController
    let is_asset = security.is_none() && segments.first() == Some(&"assets");
    // Director rule 'dev' => DevelopmentAdmin (behind DevUrlsConfirmationMiddleware)
    let is_dev = security.is_none() && segments.first() == Some(&"dev");
    // Form::forTemplate() / redirects: HTTPCacheControlMiddleware::disableCache(true) – forced, never made private
    // (AdminController::init() disables the cache too)
    let cache_forced = is_admin || security.as_ref().is_some_and(|r| r.header("cache-control").is_none_or(|c| c.contains("no-store")));
    let mut res = match security {
        Some(r) => r,
        None if is_admin => admin_request(req, &segments[1..], store, &mut auth, app),
        None if is_asset => protected_file(path, &store, &auth.session),
        None => {
            let mut failed = None;
            let mut res = if is_dev {
                dev_request(req, store, &mut auth, app, &mut failed)
            } else {
                handle_page(path, query, host, req.scheme(), store, app.engine, app.cfg, &mut failed)
            };
            if let (Some(back), Some(store)) = (res.header(PERMISSION_FAILURE_HEADER).map(str::to_string), failed) {
                res.headers.retain(|h| h.0 != PERMISSION_FAILURE_HEADER);
                if auth.member.is_some() {
                    let site_config = Value::Obj(Rc::new(siteconfig::SiteConfigData(store.site_config())));
                    // Security::singleton()->login() without Security::init(): the site's themes stay
                    let mut ctx = SecurityCtx { store: &store, req, auth: &mut auth, engine: app.engine, env_type: &app.cfg.env_type, site_config };
                    let (form, message) = ctx.permission_failure_fragments();
                    let title = app.engine.translate("SilverStripe\\Security\\Security.LOGIN", "Log in");
                    let rctx = RequestContext { scheme: req.scheme().into(), host: host.into(), url: match path.trim_matches('/') {
                        // RootURLController's request for the homepage
                        "" => HOMEPAGE_LINK.to_string(),
                        p => p.to_string(),
                    }, query: query.map(str::to_string) };
                    let body = render_security_page(store, &rctx, app.engine, app.cfg, &title, form, message);
                    res = Response { status: 403, headers: vec![("content-type", "text/html; charset=utf-8".into())], body };
                    // the login form's Form::forTemplate() disables the HTTP cache
                    res.headers.push(("cache-control", "no-cache, no-store, must-revalidate".into()));
                    res.headers.push(("vary", "X-Forwarded-Protocol".into()));
                } else {
                    // Security::permissionFailure(): the message and BackURL go to the session
                    let message = app.engine.translate(
                        "SilverStripe\\Security\\Security.NOTEPAGESECURED",
                        "That page is secured. Enter your credentials below and we will send you right along.",
                    );
                    auth.session.set("Security.Message.message", PhpValue::str(message));
                    auth.session.set("Security.Message.type", PhpValue::str("warning"));
                    auth.session.set("Security.Message.cast", PhpValue::str("text"));
                    auth.session.set("BackURL", PhpValue::str(back));
                }
            }
            res
        }
    };
    // FlysystemAssetStore::grant(): file IDs granted while rendering go to the session
    let grants = assets::store::take_grants();
    if !grants.is_empty() {
        let merged = assets::store::merge_grants(auth.session.get(assets::store::GRANTS_SESSION), &grants);
        auth.session.set(assets::store::GRANTS_SESSION, merged);
    }
    // SessionMiddleware: save (cookies set by PHP's setcookie() come first)
    auth.session.save(req);
    // ContentController::init(): CMS preview / ?stage=Stage never cache (forced);
    // HTTPCacheControlMiddleware::process(): neither does a flushed request
    if (!is_asset && (req.get_var("stage").as_deref() == Some("Stage") || req.get_var("CMSPreview").as_deref() == Some("1"))) || kernel_flushed {
        res.headers.retain(|h| h.0 != "etag");
        for h in res.headers.iter_mut().filter(|h| h.0 == "cache-control") {
            h.1 = "no-cache, no-store, must-revalidate".into();
        }
    } else if !cache_forced && !(is_dev && res.header("cache-control").is_some_and(|c| c.contains("no-store"))) && res.status < 300 && auth.session.has_data() {
        // HTTPCacheControlMiddleware::augmentState(): responses with session data are private
        for h in res.headers.iter_mut().filter(|h| h.0 == "cache-control") {
            h.1 = h.1.replace("no-cache", "private");
        }
    }
    let mut cookies = framework::control::cookie::Cookie::with_inst(|b| b.take_sent());
    cookies.append(&mut auth.session.cookies);
    if !cookies.is_empty() {
        let mut headers: Vec<(&'static str, String)> = cookies.into_iter().map(|c| ("set-cookie", c)).collect();
        headers.append(&mut res.headers);
        res.headers = headers;
    }
    res
}

/// A redirect of CanonicalURLMiddleware as Director::handleRequest() sends it: HTTPCacheControlMiddleware
/// disables the cache of a redirect, the Vary of its default state
fn canonical_response(redirect: framework::control::http_response::HTTPResponse) -> Response {
    let mut res = redirect.output();
    if res.header("content-type").is_none() {
        res.headers.insert(0, ("content-type", "text/html; charset=utf-8".into()));
    }
    res.headers.push(("vary", "X-Forwarded-Protocol".into()));
    res.headers.push(("cache-control", "no-cache, no-store, must-revalidate".into()));
    res
}

/// Director rule `admin` => AdminRootController
fn admin_request(req: &HttpRequest, rest: &[&str], mut store: DataStore, auth: &mut Auth, app: &AppCtx) -> Response {
    // AdminController::init(): Versioned::set_stage(DRAFT)
    store.stage = framework::orm::Stage::Draft;
    let security_id = match auth.member {
        Some(_) => framework::security::security_token(&mut auth.session),
        None => auth.session.get_str("SecurityID").unwrap_or_default(),
    };
    let now = chrono::Local::now().timestamp();
    let sudo_mode_active = admin::sudo_mode_controller::check(
        auth.session.get_int(admin::sudo_mode_controller::SUDO_MODE_SESSION_KEY),
        now,
    );
    let st = admin::AdminRequest {
        store,
        member: auth.member.clone(),
        req: RequestContext {
            scheme: req.scheme().into(),
            host: req.host.clone(),
            url: req.path.trim_matches('/').to_string(),
            query: req.query.clone(),
        },
        headers: req.headers.iter().map(|(k, v)| (k.to_ascii_lowercase(), v.clone())).collect(),
        security_id,
        sudo_mode_active,
        env_type: app.cfg.env_type.clone(),
        locale: app.admin_engine.locale().to_string(),
        http: req.clone(),
    };
    admin::AdminRootController::handle(st, rest, app.admin_engine, &mut auth.session)
}

/// Director rule `dev` => DevelopmentAdmin, after DevUrlsConfirmationMiddleware
/// `failed`: the store back when DevelopmentAdmin (or TaskRunner) calls Security::permissionFailure()
fn dev_request(req: &HttpRequest, mut store: DataStore, auth: &mut Auth, app: &AppCtx, failed: &mut Option<DataStore>) -> Response {
    use framework::control::middleware::confirmation_middleware::{ConfirmationRequest, Outcome};
    use framework::control::middleware::development_admin_confirmation_middleware::DevelopmentAdminConfirmationMiddleware;
    use framework::dev::dev_request::{DevRequest, DevResult};
    use framework::dev::development_admin::DevelopmentAdmin;

    let admin = DevelopmentAdmin { created_database: None };
    let env_type = app.cfg.env_type.as_str();
    // DevUrlsConfirmationMiddleware
    let link_paths = {
        let ctx = DevRequest { store: &store, req, session: &mut auth.session, engine: app.engine, env_type };
        admin.get_singleton_link_paths(&ctx)
    };
    let logged_in = auth.member.is_some();
    let mut cr = ConfirmationRequest { req, session: &mut auth.session, t: &app.engine.i18n, env_type, logged_in };
    if let Outcome::Respond(mut r) = DevelopmentAdminConfirmationMiddleware::dev_urls().process(&mut cr, &link_paths) {
        // the middleware runs before VersionedHTTPMiddleware: its stage cookie is not set
        auth.session.cookies.retain(|c| !c.starts_with("bypassStaticCache="));
        r.headers.push(("vary", "X-Forwarded-Protocol".into()));
        return r;
    }
    let allowed = {
        let ctx = DevRequest { store: &store, req, session: &mut auth.session, engine: app.engine, env_type };
        admin.init(&ctx)
    };
    let result = if allowed {
        // DevelopmentAdmin::init(): Versioned::set_stage(DRAFT)
        store.stage = framework::orm::Stage::Draft;
        let mut ctx = DevRequest { store: &store, req, session: &mut auth.session, engine: app.engine, env_type };
        admin.handle(&mut ctx)
    } else {
        DevResult::PermissionFailure
    };
    let base = format!("{}://{}", req.scheme(), req.host);
    let rctx = RequestContext { scheme: req.scheme().into(), host: req.host.clone(), url: req.path.trim_matches('/').to_string(), query: req.query.clone() };
    match result {
        DevResult::Response(mut r) => {
            // Controller::redirect(): HTTPCacheControlMiddleware disables the cache for a redirect
            if (300..400).contains(&r.status) && r.header("cache-control").is_none() {
                r.headers.push(("cache-control", "no-cache, no-store, must-revalidate".into()));
            }
            if !r.headers.iter().any(|h| h.0 == "vary") {
                r.headers.push(("vary", "X-Forwarded-Protocol".into()));
            }
            r
        }
        DevResult::PermissionFailure => {
            let vars = req.get_vars();
            let qs = if vars.is_empty() { String::new() } else { format!("?{}", build_query(&vars)) };
            let back = format!("/{}{qs}", rctx.url);
            let mut res = permission_failure(&base, &back);
            res.headers.push((PERMISSION_FAILURE_HEADER, back));
            res.headers.push(("vary", "X-Forwarded-Protocol".into()));
            *failed = Some(store);
            res
        }
        DevResult::NotFound => not_found(store, &rctx, app.engine, app.cfg),
        DevResult::NotFoundAfter(output) => {
            let mut res = not_found(store, &rctx, app.engine, app.cfg);
            res.body = output + &res.body;
            res
        }
    }
}

/// ModelAsController / RootURLController for a page request
/// `failed`: the store back when ContentController::init() fails the permission check
fn handle_page(path: &str, query: Option<&str>, host: &str, scheme: &str, store: DataStore, engine: &Engine, cfg: &AppConfig, failed: &mut Option<DataStore>) -> Response {
    let base = format!("{scheme}://{host}");
    let vars = parse_query(query.unwrap_or(""));
    // query string as HTTPRequest::getURL(true) / http_build_query() rebuilds it
    let qs = if vars.is_empty() { String::new() } else { format!("?{}", build_query(&vars)) };

    let url = path.trim_start_matches('/').to_string();

    // VersionedHTTPMiddleware: anonymous visitors may not choose the draft stage / archive
    let mut segments: Vec<&str> = url.split('/').filter(|s| !s.is_empty()).collect();
    // URL rule `$URLSegment//$Action/$ID/$OtherID`: the only public action of ContentController
    // is `index` (case-sensitive, like hasAction() with allowed_actions)
    let mut has_action = false;
    if let Some(pos) = segments.iter().skip(1).position(|s| *s == "index").map(|p| p + 1) {
        if segments.len() - pos <= 3 {
            segments.truncate(pos);
            has_action = true;
        }
    }
    // ContentControllerSearchExtension (FulltextSearchable::enable()): the `SearchForm` action of a page; an
    // action wins over a child page of the same URL segment
    let mut search_form = false;
    if crate::search::content_controller_search_extension::is_applied() && segments.len() >= 2 && segments.last().is_some_and(|s| s.eq_ignore_ascii_case("SearchForm")) {
        segments.pop();
        has_action = true;
        search_form = true;
    }
    // RootURLController: "/" renders the homepage ("/home" redirects to "/" in ContentController::init())
    let is_at_root = segments.is_empty();
    let (page, req_url) = if is_at_root {
        RootURLController::handle_request(&store)
    } else {
        (ModelAsController::get_nested_controller(&store, &segments), url.clone())
    };

    let req = RequestContext { scheme: scheme.into(), host: host.into(), url: req_url, query: query.map(|q| q.to_string()) };

    let Some(p) = page else {
        // OldPageRedirector::onBeforeHTTPError404
        if let Some(link) = OldPageRedirector::on_before_http_error_404(&store, &url) {
            return Response::redirect(join_links(&[&link, &qs]));
        }
        return not_found(store, &req, engine, cfg);
    };

    match ContentController::init(&store, &p, is_at_root, has_action) {
        InitResult::Continue => {}
        // homepage reached via its URL (not at root) -> 301 to /
        InitResult::RedirectToRoot => return Response::redirect(format!("{base}{qs}")),
        InitResult::PermissionFailure => {
            // the request's URL: RootURLController hands "/" on as a new request for the homepage link
            let back = format!("/{}{qs}", req.url);
            let mut res = permission_failure(&base, &back);
            res.headers.push((PERMISSION_FAILURE_HEADER, back));
            *failed = Some(store);
            // the controller's HTTPResponse carries Vary
            res.headers.push(("vary", "X-Forwarded-Protocol".into()));
            return res;
        }
    }

    if search_form {
        let store_base = store.base_path.clone();
        // Form::httpSubmission() of the GET form: its only (default) action is `results`
        return match crate::search::content_controller_search_extension::results(p, store, &req, &vars, engine, cfg) {
            Ok(body) => ok_response(body),
            // an uncaught exception: the friendly error of the live site (ErrorPage 500)
            Err(_) => error_response(500, crate::extensions::error_page().and_then(|h| h.format_error(500, &store_base)).unwrap_or_default()),
        };
    }

    if p.is_redirector() {
        return match RedirectorPageController::index(&store, &p) {
            RedirectorAction::Redirect(link) => Response::redirect(absolute_url(&base, &link)),
            RedirectorAction::NotFound => not_found(store, &req, engine, cfg),
            RedirectorAction::Render => ok_response(ContentController::render(p, store, &req, engine, cfg)),
        };
    }

    if let Some(code) = crate::extensions::error_page().and_then(|h| h.status_for(&p)) {
        // ErrorPageController::handleRequest() sets the status to the page's ErrorCode
        let body = ContentController::render(p, store, &req, engine, cfg);
        return error_response(code, body);
    }
    ok_response(ContentController::render(p, store, &req, engine, cfg))
}

fn ok_response(body: String) -> Response {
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

/// ErrorPage::response_for(404) (silverstripe/errorpage), else the HTTPResponse_Exception default body
fn not_found(store: DataStore, req: &RequestContext, engine: &Engine, cfg: &AppConfig) -> Response {
    let body = match crate::extensions::error_page().and_then(|h| h.response_for(404, &store)) {
        Some(ErrorBody::Page(ep)) => ContentController::render(ep, store, req, engine, cfg),
        Some(ErrorBody::Static(s)) => s,
        None => "The requested page could not be found.".to_string(),
    };
    error_response(404, body)
}

/// ProtectedFileController::handleFile() → FlysystemAssetStore::getResponseFor()
fn protected_file(path: &str, store: &DataStore, session: &framework::control::session::Session) -> Response {
    let asset = assets::store::url_decode(path.trim_start_matches('/').strip_prefix("assets").unwrap_or("").trim_start_matches('/'));
    let granted = assets::store::session_grants(session.get(assets::store::GRANTS_SESSION));
    let store_fs = assets::AssetStore::new(&store.base_path);
    match store_fs.response_for(&asset, &granted, store) {
        assets::store::AssetResponse::File { path, mut headers } => {
            headers.push(("vary", "X-Forwarded-Protocol".into()));
            // streamed by the HTTP layer (binary body)
            headers.push(("x-sendfile", path.to_string_lossy().into_owned()));
            Response { status: 200, headers, body: String::new() }
        }
        assets::store::AssetResponse::Redirect { code, location } => Response {
            status: code,
            headers: vec![
                ("content-type", "text/html; charset=utf-8".into()),
                ("location", location),
                ("vary", "X-Forwarded-Protocol".into()),
                ("cache-control", "no-cache, no-store, must-revalidate".into()),
            ],
            body: String::new(),
        },
        // HTTPResponse::outputBody(): an error without a body is rendered by ErrorPageErrorFormatter
        assets::store::AssetResponse::Error(code) => {
            error_response(code, crate::extensions::error_page().and_then(|h| h.format_error(code, &store.base_path)).unwrap_or_default())
        }
    }
}

/// internal header of handle_page(): ContentController::init() called Security::permissionFailure() for
/// this BackURL; handle() completes it with the member and the session
const PERMISSION_FAILURE_HEADER: &str = "x-ss-permission-failure";


/// Security::permissionFailure() for an anonymous visitor: 302 to the login form
fn permission_failure(base: &str, request_url: &str) -> Response {
    Response {
        status: 302,
        headers: vec![
            ("content-type", "text/html; charset=utf-8".into()),
            ("location", format!("{base}/Security/login?BackURL={}", urlencode(request_url))),
            ("cache-control", "no-cache, no-store, must-revalidate".into()),
        ],
        body: String::new(),
    }
}

fn error_response(status: u16, body: String) -> Response {
    Response {
        status,
        headers: vec![
            ("content-type", "text/html; charset=utf-8".into()),
            ("vary", "X-Forwarded-Protocol".into()),
            ("cache-control", "no-cache, no-store, must-revalidate".into()),
        ],
        body,
    }
}

/// Security::renderWrappedController(): getResponseController() – a `Page` holder (Title, URLSegment
/// Security, a random negative ID) inited as its controller – customised with the fragments and
/// rendered with getTemplatesFor() (Security_login, Security, Page, BlankPage)
fn render_security_page(store: DataStore, req: &RequestContext, engine: &Engine, cfg: &AppConfig, title: &str, form: Value, message: Option<String>) -> String {
    let id = -(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos() as i64).unwrap_or(1) % 10_000_000 + 1);
    let page = Rc::new(SiteTree {
        id,
        class_name: "Page".into(),
        can_view_type: Some("Inherit".into()),
        title: Some(title.to_string()),
        url_segment: Some("Security".into()),
        menu_title: None,
        content: None,
        meta_description: None,
        extra_meta: None,
        show_in_menus: true,
        show_in_search: true,
        sort: 0,
        parent_id: 0,
        version: 0,
        error_code: None,
        last_edited: None,
        created: None,
        redirection_type: None,
        external_url: None,
        link_to_id: 0,
        link_to_file_id: 0,
        copy_content_from_id: 0,
        copy_source: None,
    });
    // overlay keys are lower case (case-insensitive lookup)
    let mut fragments = HashMap::from([("title".to_string(), Value::text(title)), ("form".to_string(), form)]);
    if let Some(m) = message {
        fragments.insert("content".into(), Value::html(m.clone()));
        fragments.insert("message".into(), Value::html(m));
        fragments.insert("messagetype".into(), Value::text("warning"));
    }
    let templates: Vec<(String, Option<&'static str>)> =
        ["Security_login", "Security", "Page", "BlankPage"].iter().map(|t| (t.to_string(), None)).collect();
    ContentController::render_with(page, store, req, engine, cfg, Some(templates), fragments)
}

/// CLI: `ss-rust shortcode|roundtrip < input.html` – same output as tools/shortcode-php.php
pub fn shortcode_cli(mode: &str, input: &str, conn: PooledConn, engine: &Engine, cfg: &AppConfig) -> String {
    if mode == "roundtrip" {
        return framework::view::parsers::html_value::HtmlValue::new(input).get_content();
    }
    let store = DataStore::new(conn, engine.base_path.clone());
    let Some(page) = store.page_by_segment(HOMEPAGE_LINK, 0) else { return String::new() };
    let st = Rc::new(ReqState { store, current: page.clone(), generator: cfg.generator.clone() });
    let controller = framework::view::value::Value::Obj(Rc::new(ControllerData { page: PageData::value(page, &st), st: st.clone() }));
    let globals = SiteGlobals { controller, viewer: None, env_type: cfg.env_type.clone() };
    let req = RequestContext { scheme: "http".into(), host: "127.0.0.1".into(), url: String::new(), query: None };
    let _store = st.store.enter();
    let r = Renderer::new(engine, &req, &globals);
    let handlers = super::view::Shortcodes { st: &st, r: &r };
    framework::view::parsers::shortcode_parser::ShortcodeParser { handlers: &handlers }.parse(input)
}
