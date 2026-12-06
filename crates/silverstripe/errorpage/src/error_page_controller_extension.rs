//! `SilverStripe\ErrorPage\ErrorPageControllerExtension` (errorpage/src/ErrorPageControllerExtension.php): enhances
//! error handling of Controller and Form with ErrorPage generated output.

use cms::extensions::ErrorBody;
use framework::orm::DataStore;

use crate::error_page::ErrorPage;

/// `ErrorPageControllerExtension` (Extension of Controller and Form).
pub struct ErrorPageControllerExtension;

impl ErrorPageControllerExtension {
    /// onBeforeHTTPError($statusCode, $request, $errorMessage) (used by RequestHandler::httpError()): nothing for an
    /// ajax request or an AdminController, else ErrorPage::response_for() (thrown as HTTPResponse_Exception)
    pub fn on_before_http_error(
        store: &DataStore,
        status_code: u16,
        error_message: Option<&str>,
        is_ajax: bool,
        is_admin_controller: bool,
        is_dev: bool,
    ) -> Option<ErrorBody> {
        if is_ajax || is_admin_controller {
            return None;
        }
        ErrorPage::response_for(store, status_code, error_message, is_dev)
    }
}
