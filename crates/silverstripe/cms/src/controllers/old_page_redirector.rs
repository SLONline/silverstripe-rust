//! `SilverStripe\CMS\Controllers\OldPageRedirector` – the ModelAsController extension that redirects a
//! 404 to the page's current URL when the URL was one of its old (renamed / moved) URLs.

use framework::control::{join_links, urlencode};
use framework::orm::DataStore;

use crate::model::{SiteTreeStore, HOMEPAGE_LINK};
use crate::view::PageData;

/// `SilverStripe\CMS\Controllers\OldPageRedirector`
pub struct OldPageRedirector;

impl OldPageRedirector {
    /// onBeforeHTTPError404(): the new link when it differs from the request URL (the caller
    /// redirects 301 to it with the GET vars appended)
    pub fn on_before_http_error_404(store: &DataStore, url: &str) -> Option<String> {
        let params: Vec<&str> = url.split('/').filter(|s| !s.is_empty()).collect();
        if params.is_empty() {
            return None;
        }
        let page = Self::find_old_page(store, &params, Some(0), false).or_else(|| Self::find_old_page(store, &params, None, false))?;
        let clean_page = page.trim_matches('/');
        // RootURLController::get_homepage_link()
        let clean_page = if clean_page.is_empty() { HOMEPAGE_LINK } else { clean_page };
        let clean_url = url.trim_matches('/');
        if clean_page != clean_url { Some(page) } else { None }
    }

    /// find_old_page(); `parent`: Some(0) = top level, Some(id) = child of, None = anywhere
    pub fn find_old_page(store: &DataStore, params: &[&str], parent: Option<i64>, redirect: bool) -> Option<String> {
        let (first, rest) = params.split_first()?;
        let seg = rawurlencode(first);
        if seg.is_empty() {
            return None;
        }
        let mut redirect = redirect;
        let mut page = store.page_by_segment_any(&seg, parent);
        if page.is_none() {
            // an old page with this URL segment: WasPublished, LastEdited DESC, all_versions
            if let Some(rec) = store.old_page(&seg, parent) {
                page = store.page_by_id(rec.id);
                // the page no longer exists but more segments follow: the historical record is a virtual parent
                if page.is_none() && !rest.is_empty() {
                    page = Some(rec);
                }
                redirect = true;
            }
        }
        let page = page?;
        if !store.can_view(&page) {
            return None;
        }
        let link = PageData::link(store, &page, None);
        if rest.is_empty() {
            return Some(link);
        }
        if let Some(ret) = Self::find_old_page(store, rest, Some(page.id), redirect) {
            return Some(ret);
        }
        if redirect { Some(join_links(&[&link, &rest.join("/")])) } else { None }
    }
}

/// rawurlencode()
fn rawurlencode(s: &str) -> String {
    urlencode(s).replace('+', "%20").replace("%7E", "~")
}
