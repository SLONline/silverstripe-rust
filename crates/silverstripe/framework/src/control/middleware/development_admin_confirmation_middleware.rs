//! SilverStripe\Control\Middleware\DevelopmentAdminConfirmationMiddleware – the `DevUrlsConfirmationMiddleware`
//! of _config/requestprocessors.yml: confirmation of `dev/*` URLs the member may use

use super::confirmation_middleware::environment_bypass::EnvironmentBypass;
use super::confirmation_middleware::url::Url;
use super::confirmation_middleware::url_path_startswith::UrlPathStartswith;
use super::confirmation_middleware::{ConfirmationMiddleware, ConfirmationRequest, Outcome};
use super::permission_aware_confirmation_middleware::PermissionAwareConfirmationMiddleware;
use super::request_url;
use crate::control::request::HttpRequest;

/// `SilverStripe\Control\Middleware\DevelopmentAdminConfirmationMiddleware`.
pub struct DevelopmentAdminConfirmationMiddleware {
    /// The parent PermissionAwareConfirmationMiddleware.
    pub permission_aware_confirmation_middleware: PermissionAwareConfirmationMiddleware,
}

impl DevelopmentAdminConfirmationMiddleware {
    /// Injector `DevUrlsConfirmationMiddleware` (dev_urls-confirmation-middleware and its exceptions)
    pub fn dev_urls() -> Self {
        let mut base = ConfirmationMiddleware::new(vec![Box::new(UrlPathStartswith::new("dev"))]);
        base.confirmation_id = "dev-urls".into();
        base.confirmation_form_url = "/dev/confirm".into();
        base.bypasses = vec![
            Box::new(EnvironmentBypass::new(&["dev"])),
            // the confirmation form itself
            Box::new(UrlPathStartswith::new("dev/confirm")),
            // GET requests to the dev index page
            Box::new(Url::new("dev", &["GET", "HEAD"], None)),
        ];
        let mut pa = PermissionAwareConfirmationMiddleware::new(base);
        pa.enforce_authentication = false;
        DevelopmentAdminConfirmationMiddleware { permission_aware_confirmation_middleware: pa }
    }

    /// DevelopmentAdminConfirmationMiddleware::hasAccess(): the URL (or a parent path) is one of
    /// DevelopmentAdmin::getLinks() of the member
    pub fn has_access(request: &HttpRequest, registered_routes: &[String]) -> bool {
        // $request->remaining() before routing: the whole URL
        let mut url = request_url(request);
        if url.is_empty() {
            return false;
        }
        url = url.trim_end_matches('/').to_string();
        while !registered_routes.contains(&url) && url.contains('/') {
            url = url[..url.rfind('/').unwrap()].to_string();
        }
        registered_routes.contains(&url)
    }

    /// `process()`: confirmation of the request when the member may access the URL (`registered_routes` are DevelopmentAdmin's links).
    pub fn process(&self, ctx: &mut ConfirmationRequest, registered_routes: &[String]) -> Outcome {
        self.permission_aware_confirmation_middleware.process(ctx, &|req| Self::has_access(req, registered_routes), &ConfirmationMiddleware::confirmed_effect)
    }
}
