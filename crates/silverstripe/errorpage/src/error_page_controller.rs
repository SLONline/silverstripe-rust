//! `SilverStripe\ErrorPage\ErrorPageController` (errorpage/src/ErrorPageController.php)

use cms::model::SiteTree;

use crate::error_page::is_error_page;

/// The controller of an ErrorPage (PageController)
pub struct ErrorPageController;

impl ErrorPageController {
    /// init(): SSViewer::set_themes(SSViewer::config()->themes) before parent::init(). Rust: every page is rendered
    /// with the front-end engine (the admin themes are a separate engine), so there is nothing to reset.
    pub fn init() {}

    /// handleRequest(): parent::handleRequest(), then the status code of the page's ErrorCode (so permission related
    /// error pages such as 401 and 403 are rendered with their body)
    pub fn handle_request(page: &SiteTree) -> Option<u16> {
        page.error_code.filter(|_| is_error_page(page)).map(|c| c as u16)
    }
}
