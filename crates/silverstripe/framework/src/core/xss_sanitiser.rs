//! `SilverStripe\Core\XssSanitiser` – removes script-capable elements, attributes and URLs from HTML.

use html5::dom::{NodeData, NodeId, DOCUMENT};

use crate::view::parsers::html_value::HtmlValue;

/// `SilverStripe\Core\XssSanitiser`: strips XSS vectors (elements, attributes, script URLs) from HTML.
pub struct XssSanitiser {
    /// Attributes removed from every element; a leading or trailing `*` is a wildcard (`on*`).
    pub attributes_to_remove: Vec<String>,
    /// Elements removed (embed, object, script, style, svg by default).
    pub elements_to_remove: Vec<String>,
    /// Whether a removed element's children are kept in its place (default true).
    pub keep_inner_html_on_remove_element: bool,
    /// Whether `data:image/svg` URLs are stripped too (default true; PHP only turns it off in tests).
    pub remove_data_svg: bool,
}

impl Default for XssSanitiser {
    fn default() -> Self {
        XssSanitiser {
            attributes_to_remove: vec!["on*".into(), "accesskey".into()],
            elements_to_remove: ["embed", "object", "script", "style", "svg"].iter().map(|s| s.to_string()).collect(),
            keep_inner_html_on_remove_element: true,
            remove_data_svg: true,
        }
    }
}

impl XssSanitiser {
    /// XssSanitiser::sanitiseString()
    pub fn sanitise_string(&self, html: &str) -> String {
        let mut value = HtmlValue::new(html);
        self.sanitise_html_value(&mut value);
        value.get_content()
    }

    /// XssSanitiser::sanitiseHtmlValue(): every element of the document (`//*`, a snapshot in document order)
    pub fn sanitise_html_value(&self, html: &mut HtmlValue) {
        let elements: Vec<NodeId> = html.dom.descendants(DOCUMENT).into_iter().filter(|&n| html.dom.is_element(n)).collect();
        let regex = self.strip_attribute_contents_regex();
        for el in elements {
            self.sanitise_element_with(html, el, &regex);
        }
    }

    /// XssSanitiser::sanitiseElement()
    pub fn sanitise_element(&self, html: &mut HtmlValue, el: NodeId) {
        let regex = self.strip_attribute_contents_regex();
        self.sanitise_element_with(html, el, &regex);
    }

    fn sanitise_element_with(&self, html: &mut HtmlValue, el: NodeId, regex: &regex::Regex) {
        if self.strip_element(html, el) {
            return;
        }
        self.strip_attributes(html, el);
        // stripAttributeContents()
        for danger in ["lowsrc", "src", "href", "data"] {
            if let Some(v) = html.dom.attr(el, danger) {
                if regex.is_match(&normalise_attribute_content(v)) {
                    remove_attr(html, el, danger);
                }
            }
        }
    }

    fn strip_element(&self, html: &mut HtmlValue, el: NodeId) -> bool {
        let Some(tag) = html.dom.tag_name(el) else { return false };
        if !self.elements_to_remove.iter().any(|e| e == tag) {
            return false;
        }
        let parent = html.dom.parent(el);
        if let Some(p) = parent.filter(|_| self.keep_inner_html_on_remove_element) {
            for child in html.dom.nodes[el].children.clone() {
                html.dom.insert_before(p, child, el);
            }
        }
        html.dom.detach(el);
        true
    }

    fn strip_attributes(&self, html: &mut HtmlValue, el: NodeId) {
        let names: Vec<String> = match &html.dom.nodes[el].data {
            NodeData::Element { attrs, .. } => attrs.iter().map(|(k, _)| k.clone()).collect(),
            _ => return,
        };
        for name in names.iter().rev() {
            let remove = self.attributes_to_remove.iter().any(|r| {
                if let Some(suffix) = r.strip_prefix('*') {
                    name.ends_with(&suffix.replace('*', ""))
                } else if let Some(prefix) = r.strip_suffix('*') {
                    name.starts_with(&prefix.replace('*', ""))
                } else {
                    name == r
                }
            });
            if remove {
                remove_attr(html, el, name);
            }
        }
    }

    /// XssSanitiser::getStripAttributeContentsRegex()
    fn strip_attribute_contents_regex(&self) -> regex::Regex {
        let mut parts: Vec<String> = ["javascript:", "data:text/html", "data:application/xhtml+xml", "data:text/xml", "data:application/xml", "vbscript:"]
            .iter()
            .map(|s| split_with_whitespace_regex(s))
            .collect();
        if self.remove_data_svg {
            parts.push(split_with_whitespace_regex("data:image/svg"));
        }
        regex::Regex::new(&format!(r"(?i)^(\s|\x08)*({})(\s|\x08)*", parts.join("|"))).unwrap()
    }
}

fn split_with_whitespace_regex(s: &str) -> String {
    s.chars().map(|c| regex::escape(&c.to_string())).collect::<Vec<_>>().join(r"\s*")
}

/// XssSanitiser::normaliseAttributeContent()
fn normalise_attribute_content(s: &str) -> String {
    s.chars().filter(|&c| !matches!(c, '\x00'..='\x08' | '\x0E'..='\x1F' | '\x7F')).collect()
}

fn remove_attr(html: &mut HtmlValue, el: NodeId, name: &str) {
    if let NodeData::Element { attrs, .. } = &mut html.dom.nodes[el].data {
        attrs.retain(|(k, _)| k != name);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn sanitise() {
        let s = super::XssSanitiser::default();
        assert_eq!(s.sanitise_string("<b onclick=\"x\">Pozor</b> & tak<script>alert(1)</script>"), "<b>Pozor</b> &amp; takalert(1)");
        assert_eq!(s.sanitise_string("<a href=\" java script:x\" accesskey=\"k\">x</a>"), "<a>x</a>");
        assert_eq!(s.sanitise_string("<svg><g>t</g></svg><img src=\"DATA:image/svg+xml,1\" onerror=1 alt=\"\">"), "<g>t</g><img alt=\"\">");
    }
}
