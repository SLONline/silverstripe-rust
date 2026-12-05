//! masterminds/html5 (the HTML5 parser SilverStripe's HTMLValue uses) and the libxml2
//! HTML serializer behind PHP's DOMDocument::saveHTML().

pub mod dom;
pub mod html5;
pub mod libxml;
pub mod xml;
pub mod xpath;
mod php;

pub use html5::{HTML5, Options};

/// HTML5::loadHTML() with ['disable_html_ns' => true] (as HTMLValue::setContent() parses)
pub fn parse(input: &str) -> dom::Dom {
    HTML5::new(Options { disable_html_ns: true, ..Default::default() }).load_html(input, None)
}
