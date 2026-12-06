//! SilverStripe\Security\Confirmation\Handler – the request handler of the confirmation form
//! (`$StorageID!/$Action//$ID/$OtherID`: index and Form)

use crate::control::join_links;

/// PHP class name `SilverStripe\Security\Confirmation\Handler`.
pub const HANDLER_CLASS: &str = "SilverStripe\\Security\\Confirmation\\Handler";

/// `Confirmation\Handler`: the request handler that shows and processes the confirmation form.
pub struct Handler {
    /// the request's URL (HTTPRequest::getURL()), e.g. `dev/confirm/dev-urls`
    pub request_url: String,
    /// `$StorageID` of the URL
    pub storage_id: String,
}

impl Handler {
    /// Handler::Link(): the base URL, the request's URL and the action
    pub fn link(&self, action: Option<&str>) -> String {
        join_links(&["/", &self.request_url, action.unwrap_or("")])
    }

    /// Handler::index() title
    pub fn form_title(t: &crate::view::i18n::Translator) -> String {
        t.t(&format!("{HANDLER_CLASS}.FORM_TITLE"), "Confirm potentially dangerous action", &[])
    }

    /// Handler::securityTokenEnabled()
    pub fn security_token_enabled(&self) -> bool {
        false
    }
}
