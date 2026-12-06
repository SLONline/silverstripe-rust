//! SilverStripe\Control\Middleware\PermissionAwareConfirmationMiddleware – asks for a confirmation only
//! when the member has access to what the request does

use super::confirmation_middleware::{redirect_response, ConfirmationMiddleware, ConfirmationRequest, Outcome};
use super::request_url_with_query;
use crate::control::request::HttpRequest;
use crate::control::urlencode;
use crate::security::confirmation::item::Item;

/// `SilverStripe\Control\Middleware\PermissionAwareConfirmationMiddleware`.
pub struct PermissionAwareConfirmationMiddleware {
    /// The wrapped ConfirmationMiddleware.
    pub confirmation_middleware: ConfirmationMiddleware,
    /// `$affectedPermissions`: confirmation is only asked from members with one of these.
    pub affected_permissions: Vec<String>,
    /// `$enforceAuthentication`: redirect anonymous users to the login form instead of passing the request on.
    pub enforce_authentication: bool,
}

impl PermissionAwareConfirmationMiddleware {
    /// `__construct()`: no affected permissions, authentication enforced.
    pub fn new(confirmation_middleware: ConfirmationMiddleware) -> Self {
        PermissionAwareConfirmationMiddleware { confirmation_middleware, affected_permissions: vec![], enforce_authentication: true }
    }

    /// PermissionAwareConfirmationMiddleware::hasAccess(): any of the affected permissions
    pub fn has_access(&self, check: &dyn Fn(&[&str]) -> bool) -> bool {
        self.affected_permissions.iter().any(|p| check(&[p.as_str()]))
    }

    /// PermissionAwareConfirmationMiddleware::getAuthenticationRedirect(): the login form with BackURL
    pub fn get_authentication_redirect(&self, req: &HttpRequest) -> crate::control::Response {
        let back = request_url_with_query(req);
        let host = req.host.as_str();
        redirect_response(&format!("{}://{host}/Security/login?BackURL={}", req.scheme(), urlencode(&back)))
    }

    /// PermissionAwareConfirmationMiddleware::processItems(); `has_access` is hasAccess() of the concrete
    /// middleware, `confirmed_effect` its confirmedEffect()
    pub fn process_items(
        &self,
        ctx: &mut ConfirmationRequest,
        items: Vec<Item>,
        has_access: &dyn Fn(&HttpRequest) -> bool,
        confirmed_effect: &dyn Fn(&HttpRequest) -> Option<crate::control::Response>,
    ) -> Outcome {
        if !ctx.logged_in {
            if self.enforce_authentication {
                return Outcome::Respond(self.get_authentication_redirect(ctx.req));
            }
            // assume the user does not have permissions anyway
            return Outcome::Delegate;
        }
        if !has_access(ctx.req) {
            return Outcome::Delegate;
        }
        self.confirmation_middleware.process_items(ctx, items, confirmed_effect)
    }

    /// `process()`: ConfirmationMiddleware's process() with this middleware's processItems().
    pub fn process(
        &self,
        ctx: &mut ConfirmationRequest,
        has_access: &dyn Fn(&HttpRequest) -> bool,
        confirmed_effect: &dyn Fn(&HttpRequest) -> Option<crate::control::Response>,
    ) -> Outcome {
        self.confirmation_middleware.process(ctx, &|ctx, items| self.process_items(ctx, items, has_access, confirmed_effect))
    }
}
