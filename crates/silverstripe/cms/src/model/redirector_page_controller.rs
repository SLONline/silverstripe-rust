//! `SilverStripe\CMS\Model\RedirectorPageController`

use framework::orm::DataStore;

use crate::model::{SiteTree, SiteTreeStore};


/// The PHP class name of RedirectorPageController.
pub const CLASS: &str = "SilverStripe\\CMS\\Model\\RedirectorPageController";

/// what index() answers
pub enum RedirectorAction {
    /// 301 to the redirection link
    Redirect(String),
    /// httpError(404): missing_redirect_is_404 and the target page / file is missing
    NotFound,
    /// handleIndex: the page rendered with getContent()'s setup message
    Render,
}

/// `SilverStripe\CMS\Model\RedirectorPageController`
pub struct RedirectorPageController;

impl RedirectorPageController {
    /// missing_redirect_is_404
    pub const MISSING_REDIRECT_IS_404: bool = true;

    /// index()
    pub fn index(store: &DataStore, page: &SiteTree) -> RedirectorAction {
        if let Some(link) = crate::model::redirector_page::RedirectorPage::redirection_link(store, page) {
            return RedirectorAction::Redirect(link);
        }
        // a missing LinkTo() / LinkToFile() (RedirectionType defaults to Internal)
        let missing = match page.redirection_type.as_deref().unwrap_or("Internal") {
            "Internal" => store.page_by_id(page.link_to_id).is_none(),
            "File" => assets::File::by_id(store, page.link_to_file_id).is_none(),
            _ => false,
        };
        if missing && Self::MISSING_REDIRECT_IS_404 {
            return RedirectorAction::NotFound;
        }
        RedirectorAction::Render
    }

    /// getContent()
    pub fn get_content() -> String {
        // _t('RedirectorPageController.HASBEENSETUP') – the default text (no translation for en_US)
        "<p class=\"message-setupWithoutRedirect\">A redirector page has been set up without anywhere to redirect to.</p>".into()
    }
}
