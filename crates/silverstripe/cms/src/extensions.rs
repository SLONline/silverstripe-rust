//! Extension points of silverstripe/cms that other modules hook into (Extensible / Injector
//! equivalents). Modules register themselves once at startup (app/src/main.rs).

use std::path::Path;
use std::rc::Rc;
use std::sync::{Arc, OnceLock};

use framework::orm::DataStore;

use crate::model::SiteTree;

/// Hooks silverstripe/errorpage provides (ErrorPage::response_for(), ErrorPageControllerExtension,
/// ErrorPageFileExtension, ErrorPageErrorFormatter)
pub trait ErrorPageHooks: Send + Sync {
    /// `ErrorPage::response_for($code)`: the error page record to render, or a static body
    fn response_for(&self, code: u16, store: &DataStore) -> Option<ErrorBody>;
    /// `ErrorPageFileExtension::getErrorRecordFor($code)`: the error page shown for a missing file
    fn error_record_for(&self, code: u16, store: &DataStore) -> Option<Rc<SiteTree>>;
    /// `ErrorPageErrorFormatter`: body for an error response that has none (static error file)
    fn format_error(&self, code: u16, base: &Path) -> Option<String>;
    /// `ErrorPageController::handleRequest()`: the status an error page record is served with
    fn status_for(&self, page: &SiteTree) -> Option<u16>;
}

/// What `ErrorPage::response_for()` answers with
pub enum ErrorBody {
    /// render this ErrorPage record
    Page(Rc<SiteTree>),
    /// the static `error-<code>.html` content
    Static(String),
}

static ERROR_PAGE: OnceLock<Arc<dyn ErrorPageHooks>> = OnceLock::new();

/// Register the errorpage module (once, at startup)
pub fn register_error_page(h: Arc<dyn ErrorPageHooks>) {
    let _ = ERROR_PAGE.set(h);
}

/// The registered errorpage module, if any.
pub fn error_page() -> Option<&'static dyn ErrorPageHooks> {
    ERROR_PAGE.get().map(|h| h.as_ref())
}
