//! symfony/dom-crawler: the Crawler over an HTML document (XPath filtering, children, attributes) and the
//! Form of a page with its fields (what SilverStripe's TestSession::submitForm() uses), on the arena DOM
//! and DOMXPath of the html5 crate.

pub mod abstract_uri_element;
pub mod crawler;
pub mod field;
pub mod form;
pub mod form_field_registry;
pub mod image;
pub mod link;
pub mod uri_resolver;

pub use crawler::{Crawler, Evaluated, Extracted};
pub use image::Image;
pub use link::Link;
pub use form::Form;

/// PHP's loose `==` of two strings: numeric strings compare as numbers
pub(crate) fn loose_eq(a: &str, b: &str) -> bool {
    fn num(s: &str) -> Option<f64> {
        let t = s.trim_start_matches([' ', '\t', '\n', '\r', '\x0b', '\x0c']).trim_end_matches([' ', '\t', '\n', '\r', '\x0b', '\x0c']);
        if t.is_empty() || !t.chars().all(|c| c.is_ascii_digit() || matches!(c, '.' | '-' | '+' | 'e' | 'E')) {
            return None;
        }
        t.parse().ok()
    }
    match (num(a), num(b)) {
        (Some(x), Some(y)) => x == y,
        _ => a == b,
    }
}
