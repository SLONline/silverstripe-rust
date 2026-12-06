//! A port of the parts of libxml2 2.10.3 that PHP's DOMDocument::loadHTML runs, used by
//! HTMLPurifier_Lexer_DOMLex (lexer/dom_lex.rs).

pub(crate) mod chvalid;
pub(crate) mod html_parser;
pub(crate) mod tables;
pub(crate) mod tree;

use tree::{Document, NodeId, NodeType};

fn json_str(out: &mut String, s: &str) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

fn dump_node(doc: &Document, id: NodeId, out: &mut String) {
    let n = doc.node(id);
    let s = |o: &Option<String>| o.clone().unwrap_or_default();
    match n.node_type {
        NodeType::Element => {
            out.push_str("[\"E\",");
            json_str(out, &s(&n.name));
            out.push_str(",[");
            for (i, (name, value)) in n.attributes.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push('[');
                json_str(out, name);
                out.push(',');
                json_str(out, value.as_deref().unwrap_or(""));
                out.push(']');
            }
            out.push_str("],[");
            for (i, &c) in n.children.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                dump_node(doc, c, out);
            }
            out.push_str("]]");
        }
        NodeType::Text | NodeType::CDataSection | NodeType::Comment => {
            out.push_str(match n.node_type {
                NodeType::Text => "[\"T\",",
                NodeType::CDataSection => "[\"C\",",
                _ => "[\"M\",",
            });
            json_str(out, &s(&n.content));
            out.push(']');
        }
        NodeType::Pi => {
            out.push_str("[\"P\",");
            json_str(out, &s(&n.name));
            out.push(',');
            json_str(out, &s(&n.content));
            out.push(']');
        }
        NodeType::DocumentType => {
            out.push_str("[\"D\",");
            json_str(out, &s(&n.name));
            out.push(',');
            json_str(out, &s(&n.external_id));
            out.push(',');
            json_str(out, &s(&n.system_id));
            out.push(']');
        }
    }
}

/// The tree of DOMDocument::loadHTML($html, $options) as the JSON dump of
/// tools/htmlpurifier/libxml-dom-php.php (for the compare script).
#[doc(hidden)]
pub fn dump_html(html: &str, options: u32) -> String {
    let doc = html_parser::load_html(html, options);
    let mut out = String::from("[");
    for (i, &c) in doc.children.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        dump_node(&doc, c, &mut out);
    }
    out.push(']');
    out
}

#[cfg(test)]
mod tests {
    use super::dump_html;

    const HEAD: &str = r#"<html><head><meta http-equiv="Content-Type" content="text/html; charset=utf-8" /></head><body><div>"#;
    const META: &str = r#"["E","head",[],[["E","meta",[["http-equiv","Content-Type"],["content","text/html; charset=utf-8"]],[]]]]"#;
    const DTD: &str = r#"["D","html","-//W3C//DTD HTML 4.0 Transitional//EN","http://www.w3.org/TR/REC-html40/loose.dtd"]"#;

    fn body(html: &str) -> String {
        let out = dump_html(&format!("{HEAD}{html}</div></body></html>"), 0);
        let prefix = format!(r#"[{DTD},["E","html",[],[{META},["E","body",[],["#);
        assert!(out.starts_with(&prefix), "{out}");
        out[prefix.len()..out.len() - "]]]]]".len()].to_string()
    }

    // expected trees from PHP DOMDocument::loadHTML (libxml2 2.10.3)
    #[test]
    fn implied_and_auto_closed_elements() {
        assert_eq!(body("<p>a<p>b"), r#"["E","div",[],[["E","p",[],[["T","a"]]],["E","p",[],[["T","b"]]]]]"#);
        assert_eq!(body("</div>after"), r#"["E","div",[],[]],["T","after"]"#);
    }

    #[test]
    fn script_content_is_cdata() {
        assert_eq!(body("<script>a</b>c</script>"), r#"["E","div",[],[["E","script",[],[["C","ac"]]]]]"#);
    }

    #[test]
    fn attributes_and_references() {
        assert_eq!(
            body("<input disabled checked=x foo>"),
            r#"["E","div",[],[["E","input",[["disabled","disabled"],["checked","x"],["foo",""]],[]]]]"#
        );
        assert_eq!(
            body("a &amp &ampx; &#0; <a title=\"x&#0;y\">"),
            r#"["E","div",[],[["T","a &amp &ampx;  "],["E","a",[["title","x"]],[]]]]"#
        );
        assert_eq!(body("<foo:bar>t</foo:bar>"), r#"["E","div",[],[["E","bar",[],[["T","t"]]]]]"#);
    }
}
