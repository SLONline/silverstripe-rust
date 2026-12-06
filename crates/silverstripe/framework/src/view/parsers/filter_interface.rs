//! SilverStripe\View\Parsers\FilterInterface

/// A filter that transforms a string (e.g. a page title into a URL segment)
pub trait FilterInterface {
    /// The filtered string.
    fn filter(&self, name: &str) -> String;
}
