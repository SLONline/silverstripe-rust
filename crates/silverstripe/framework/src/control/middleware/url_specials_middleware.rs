//! SilverStripe\Control\Middleware\URLSpecialsMiddleware – `?flush` (and `dev/build`) of a live site
//! needs a confirmation by an administrator; the flush happens on the next request

pub mod flush_scheduler;

use self::flush_scheduler::FlushScheduler;
use super::confirmation_middleware::environment_bypass::EnvironmentBypass;
use super::confirmation_middleware::get_parameter::GetParameter;
use super::confirmation_middleware::url_path_startswith::UrlPathStartswith;
use super::confirmation_middleware::{redirect_response, ConfirmationMiddleware, ConfirmationRequest, Outcome};
use super::permission_aware_confirmation_middleware::PermissionAwareConfirmationMiddleware;
use super::request_url_with_query;
use crate::control::request::HttpRequest;
use crate::control::{build_query, join_links, Response};
use crate::php_hash::{bin2hex, random_bytes};

/// `SilverStripe\Control\Middleware\URLSpecialsMiddleware`.
pub struct URLSpecialsMiddleware {
    /// The parent PermissionAwareConfirmationMiddleware.
    pub permission_aware_confirmation_middleware: PermissionAwareConfirmationMiddleware,
}

impl FlushScheduler for URLSpecialsMiddleware {}

impl URLSpecialsMiddleware {
    /// __construct(), with the properties of the Injector service (_config/requestprocessors.yml)
    pub fn new() -> Self {
        let mut base = ConfirmationMiddleware::new(vec![Box::new(GetParameter::new("flush"))]);
        base.confirmation_id = "url-specials".into();
        base.confirmation_form_url = "/dev/confirm".into();
        base.bypasses = vec![Box::new(EnvironmentBypass::new(&["dev"])), Box::new(UrlPathStartswith::new("dev/confirm"))];
        let mut pa = PermissionAwareConfirmationMiddleware::new(base);
        pa.enforce_authentication = true;
        pa.affected_permissions = vec!["ADMIN".into()];
        URLSpecialsMiddleware { permission_aware_confirmation_middleware: pa }
    }

    /// buildImpactRedirect($request): a redirect to the same URL (with a cache busting token) when a flush
    /// was scheduled
    pub fn build_impact_redirect(&self, request: &HttpRequest, kernel_is_flushed: Option<bool>, schedule: &dyn Fn() -> bool) -> Option<Response> {
        if !self.schedule_flush(request, kernel_is_flushed, schedule) {
            return None;
        }
        // the token only purpose is to invalidate browser/proxy cache
        let mut request = request.clone();
        let mut vars = request.get_vars();
        vars.retain(|(k, _)| k != "urlspecialstoken");
        vars.push(("urlspecialstoken".into(), bin2hex(&random_bytes(4))));
        request.query = Some(build_query(&vars));
        // Director::baseURL() joined with the URL; HTTPResponse::redirect() keeps it relative
        Some(redirect_response(&join_links(&["/", &request_url_with_query(&request)])))
    }

    /// confirmedEffect($request): HTTPCacheControlMiddleware::disableCache(true) for the redirect
    pub fn confirmed_effect(&self, request: &HttpRequest, kernel_is_flushed: Option<bool>, schedule: &dyn Fn() -> bool) -> Option<Response> {
        let response = self.build_impact_redirect(request, kernel_is_flushed, schedule)?;
        crate::control::http_cache_control_middleware::HTTPCacheControlMiddleware::disable_cache_forced();
        Some(response)
    }

    /// process(); `check` is Permission::check() of the current member
    pub fn process(&self, ctx: &mut ConfirmationRequest, check: &dyn Fn(&[&str]) -> bool, kernel_is_flushed: Option<bool>, schedule: &dyn Fn() -> bool) -> Outcome {
        let pa = &self.permission_aware_confirmation_middleware;
        pa.process(ctx, &|_| pa.has_access(check), &|req| self.confirmed_effect(req, kernel_is_flushed, schedule))
    }
}

impl Default for URLSpecialsMiddleware {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn impact_redirect_adds_token() {
        let m = URLSpecialsMiddleware::new();
        let req = HttpRequest { method: "GET".into(), path: "/about-us".into(), query: Some("flush=1".into()), host: "h".into(), ..Default::default() };
        let scheduled = Cell::new(false);
        let r = m.build_impact_redirect(&req, Some(false), &|| {
            scheduled.set(true);
            true
        });
        let loc = r.unwrap().header("location").unwrap().to_string();
        assert!(loc.starts_with("/about-us?flush=1&urlspecialstoken="), "{loc}");
        assert!(scheduled.get());
        // an already flushed kernel: nothing to do
        assert!(m.build_impact_redirect(&req, Some(true), &|| true).is_none());
        let plain = HttpRequest { path: "/about-us".into(), ..req.clone() };
        let plain = HttpRequest { query: None, ..plain };
        assert!(m.build_impact_redirect(&plain, Some(false), &|| true).is_none());
    }
}
