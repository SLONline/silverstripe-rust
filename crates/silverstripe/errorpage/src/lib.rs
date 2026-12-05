//! silverstripe/errorpage – ErrorPage records, static error files and the error formatter.
//! Hooks into silverstripe/cms through `cms::extensions::ErrorPageHooks`.

pub mod error_page;
pub mod error_page_controller;
pub mod error_page_controller_extension;
pub mod error_page_error_formatter;
pub mod error_page_file_extension;

use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

use cms::extensions::{ErrorBody, ErrorPageHooks};
use cms::model::SiteTree;
use framework::orm::DataStore;

use crate::error_page_controller::ErrorPageController;
use crate::error_page_controller_extension::ErrorPageControllerExtension;
use crate::error_page_error_formatter::ErrorPageErrorFormatter;
use crate::error_page_file_extension::ErrorPageFileExtension;

/// Register ErrorPage with the ORM (after `Page`)
pub fn register_orm() {
    framework::orm::data_object_schema::register_class(&error_page::SPEC, &error_page::HOOKS);
}

/// The module's extensions and Injector services as seen by silverstripe/cms (errorpage/_config)
pub struct ErrorPageModule;

impl ErrorPageHooks for ErrorPageModule {
    /// ErrorPageControllerExtension::onBeforeHTTPError() of a front-end controller (not ajax, not admin; the
    /// environment is live)
    fn response_for(&self, code: u16, store: &DataStore) -> Option<ErrorBody> {
        ErrorPageControllerExtension::on_before_http_error(store, code, None, false, false, false)
    }

    fn error_record_for(&self, code: u16, store: &DataStore) -> Option<Rc<SiteTree>> {
        ErrorPageFileExtension::get_error_record_for(store, code)
    }

    /// ErrorPageErrorFormatter::output() of a non-ajax request
    fn format_error(&self, code: u16, base: &Path) -> Option<String> {
        ErrorPageErrorFormatter::output(base, code, false, "")
    }

    fn status_for(&self, page: &SiteTree) -> Option<u16> {
        ErrorPageController::handle_request(page)
    }
}

/// Register the module's hooks with cms
pub fn register() {
    cms::extensions::register_error_page(Arc::new(ErrorPageModule));
    cms::model::site_tree_cms_fields::register_cms_fields(error_page::CLASS, error_page::ErrorPage::get_cms_fields);
}
