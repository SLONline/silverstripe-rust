//! SilverStripe\Control\Middleware – the HTTP middlewares ported so far

pub mod allowed_hosts_middleware;
pub mod canonical_url_middleware;
pub mod change_detection_middleware;
pub mod confirmation_middleware;
pub mod development_admin_confirmation_middleware;
pub mod exec_metric_middleware;
pub mod http_cache_control_middleware;
pub mod http_middleware;
pub mod http_middleware_aware;
pub mod permission_aware_confirmation_middleware;
pub mod rate_limit_middleware;
pub mod request_handler_middleware_adapter;
pub mod session_middleware;
pub mod trusted_proxy_middleware;
pub mod url_specials_middleware;

use crate::control::request::HttpRequest;
use crate::control::build_query;

/// HTTPRequest::getURL(): the path without leading, trailing or doubled slashes
pub fn request_url(req: &HttpRequest) -> String {
    let mut out = String::new();
    for part in req.path.split('/').filter(|p| !p.is_empty()) {
        if !out.is_empty() {
            out.push('/');
        }
        out.push_str(part);
    }
    out
}

/// HTTPRequest::getURL(true): with `?` and the GET variables (http_build_query())
pub fn request_url_with_query(req: &HttpRequest) -> String {
    let vars = req.get_vars();
    let url = request_url(req);
    if vars.is_empty() {
        url
    } else {
        format!("{url}?{}", build_query(&vars))
    }
}
