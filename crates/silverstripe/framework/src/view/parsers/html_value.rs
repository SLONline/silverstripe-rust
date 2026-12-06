//! SilverStripe\View\Parsers\HTMLValue (HTML5Value with masterminds/html5 + libxml saveHTML)

use html5::dom::{Dom, NodeId};
use html5::{self, libxml};
use crate::view::value::raw2xml;

/// `HTMLValue` / `HTML5Value`: an HTML fragment parsed into a document (wrapped in html/head/body).
pub struct HtmlValue {
    /// the parsed document
    pub dom: Dom,
}

/// preg_replace('#</?(html|head(?!er)|body)[^>]*>#si', '', $content)
fn strip_document_tags(content: &str) -> String {
    let b = content.as_bytes();
    let mut out = String::with_capacity(content.len());
    let mut last = 0;
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'<' {
            let mut j = i + 1;
            if b.get(j) == Some(&b'/') {
                j += 1;
            }
            let word = |w: &str| b.len() >= j + w.len() && b[j..j + w.len()].eq_ignore_ascii_case(w.as_bytes());
            let name_end = if word("html") || word("body") {
                Some(j + 4)
            } else if word("head") && !(b.len() >= j + 6 && b[j + 4..j + 6].eq_ignore_ascii_case(b"er")) {
                Some(j + 4)
            } else {
                None
            };
            if let Some(mut k) = name_end {
                while k < b.len() && b[k] != b'>' {
                    k += 1;
                }
                if k < b.len() {
                    out.push_str(&content[last..i]);
                    last = k + 1;
                    i = k + 1;
                    continue;
                }
            }
        }
        i += 1;
    }
    out.push_str(&content[last..]);
    out
}

impl HtmlValue {
    /// HTMLValue::create($content) / setContent()
    pub fn new(content: &str) -> Self {
        let content = strip_document_tags(content);
        let doc = format!(
            "<html><head><meta http-equiv=\"content-type\" content=\"text/html; charset=utf-8\"></head><body>{content}</body></html>"
        );
        HtmlValue { dom: html5::parse(&doc) }
    }

    /// The `<body>` element (holds the fragment).
    pub fn body(&self) -> Option<NodeId> {
        self.dom.find_element("body")
    }

    /// HTMLValue::getContent()
    pub fn get_content(&self) -> String {
        let Some(body) = self.body() else { return String::new() };
        // attribute values are swapped for placeholders before saveHTML() and restored afterwards
        let mut values: Vec<String> = vec![];
        let mut out = String::new();
        libxml::dump_children(&self.dom, body, &mut out, &mut |v: &str| {
            values.push(v.to_string());
            format!("__HTMLVALUE_{}", values.len() - 1)
        });
        let out = restore_placeholders(&out, &values);
        out.replace('\u{a0}', "&nbsp;")
    }
}

/// preg_replace_callback('/__HTMLVALUE_(\d+)/', fn => Convert::raw2att($attrs[$m[0]]))
fn restore_placeholders(s: &str, values: &[String]) -> String {
    const KEY: &str = "__HTMLVALUE_";
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(p) = rest.find(KEY) {
        let after = &rest[p + KEY.len()..];
        let digits = after.bytes().take_while(u8::is_ascii_digit).count();
        if digits == 0 {
            out.push_str(&rest[..p + KEY.len()]);
            rest = after;
            continue;
        }
        out.push_str(&rest[..p]);
        if let Some(v) = after[..digits].parse::<usize>().ok().and_then(|i| values.get(i)) {
            out.push_str(&raw2xml(v));
        }
        rest = &after[digits..];
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip() {
        let t = |i: &str| HtmlValue::new(i).get_content();
        assert_eq!(t("<p>a<span/>b</p><div/>x"), "<p>a<span>b</span></p><div>x</div>");
        assert_eq!(t("<b><i>x</b>y</i>z"), "<b><i>x</i></b>yz");
        assert_eq!(t("<p>a<div>b</div>c</p>"), "<p>a</p><div>b</div>c");
        assert_eq!(t("&copy &amp x &#x41; &notin; &unknown; &lt"), "&amp;copy &amp;amp x A ∉ &amp;unknown; &amp;lt");
        assert_eq!(t("<li></li><dd></dd><option></option><colgroup></colgroup>X"), "<li><dd></dd><option></option><colgroup></colgroup>X");
        assert_eq!(
            t("<embed><basefont><isindex><frame><param><keygen><source><area><base><link><meta>"),
            "<embed></embed><basefont><isindex><frame><param><keygen></keygen><source></source><area><base><link><meta>"
        );
        assert_eq!(t("<![CDATA[x<y]]><?php echo 1 ?>z<!doctype html>q"), "x<y<?php echo 1 >zq");
        assert_eq!(t("a\r\nb\rc"), "a\nb\nc");
        assert_eq!(t("<option selected>x</option><td>x</td><li>x</li>"), "<option selected>x</option><td>x</td><li>x</li>");
        assert_eq!(t("<p class=\"x\" data-a='1\"2'>&nbsp;</p>"), "<p class=\"x\" data-a=\"1&quot;2\">&nbsp;</p>");
    }
}
