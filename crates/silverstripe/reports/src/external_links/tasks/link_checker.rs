//! `SilverStripe\Reports\ExternalLinks\Tasks\LinkChecker` – checks the HTTP status of a link

/// `LinkChecker`.
pub trait LinkChecker {
    /// checkLink(): the HTTP status code, or None if the link is not checkable (not an external link)
    fn check_link(&self, href: &str) -> Option<i64>;
}
