//! SilverStripe\Control\Middleware\ConfirmationMiddleware\AjaxBypass – ajax requests need no confirmation

use super::Bypass;
use crate::control::request::HttpRequest;

/// `ConfirmationMiddleware\AjaxBypass`: bypasses confirmation for ajax requests.
pub struct AjaxBypass;

impl Bypass for AjaxBypass {
    /// checkRequestForBypass(): HTTPRequest::isAjax()
    fn check_request_for_bypass(&self, request: &HttpRequest, _env_type: &str) -> bool {
        request.is_ajax()
    }
}
