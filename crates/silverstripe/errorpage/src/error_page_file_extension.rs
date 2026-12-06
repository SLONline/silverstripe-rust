//! `SilverStripe\ErrorPage\ErrorPageFileExtension` (errorpage/src/ErrorPageFileExtension.php): decorates
//! FileShortcodeProvider with ErrorPage support.

use std::rc::Rc;

use cms::model::SiteTree;
use framework::orm::DataStore;

use crate::error_page::ErrorPageStore;

/// `ErrorPageFileExtension` (Extension of FileShortcodeProvider).
pub struct ErrorPageFileExtension;

impl ErrorPageFileExtension {
    /// getErrorRecordFor($statusCode) (used by File::handle_shortcode()): the substitute ErrorPage for the code
    pub fn get_error_record_for(store: &DataStore, status_code: u16) -> Option<Rc<SiteTree>> {
        store.error_page(status_code as i64)
    }
}
