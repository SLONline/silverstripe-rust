//! `SilverStripe\ErrorPage\ErrorPageErrorFormatter` (errorpage/src/ErrorPageErrorFormatter.php): ErrorPage-gnostic
//! error output (Monolog `FormatterInterface.friendly`), used for error responses without a body.

use std::path::Path;

use crate::error_page::ErrorPage;

/// `ErrorPageErrorFormatter`: the friendly error formatter that renders the ErrorPage of a status code.
pub struct ErrorPageErrorFormatter;

impl ErrorPageErrorFormatter {
    /// output($statusCode): plain text for ajax (`getTitle()`), the cached ErrorPage content, else None for the
    /// parent DebugViewFriendlyErrorFormatter::output()
    pub fn output(base: &Path, status_code: u16, is_ajax: bool, title: &str) -> Option<String> {
        // Ajax content is plain-text only
        if is_ajax {
            return Some(title.to_string());
        }
        // Determine if cached ErrorPage content is available
        ErrorPage::get_content_for_errorcode(base, status_code)
    }
}
