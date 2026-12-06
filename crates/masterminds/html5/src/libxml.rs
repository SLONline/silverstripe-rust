//! libxml2 2.10 HTML serializer (htmlNodeDumpFormatOutput, format=0) as used by
//! PHP's DOMDocument::saveHTML().

use super::dom::{Dom, NodeData, NodeId};

/// html40ElementTable entries with `empty` set
const EMPTY: &[&str] = &["area", "base", "basefont", "br", "col", "frame", "hr", "img", "input", "isindex", "link", "meta", "param"];

/// htmlIsBooleanAttr()
const BOOLEAN_ATTRS: &[&str] = &[
    "checked", "compact", "declare", "defer", "disabled", "ismap", "multiple", "nohref", "noresize", "noshade", "nowrap",
    "readonly", "selected",
];

/// htmlAttrDumpOutput()'s escaping of an attribute value (what saveHTML() writes when no placeholders
/// stand for the values)
pub fn escape_attr(v: &str) -> String {
    let mut out = String::with_capacity(v.len());
    for c in v.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            c => out.push(c),
        }
    }
    out
}

/// Serialize the children of `node`. `attr` maps every attribute value to its output form
/// (HTMLValue replaces them with placeholders before calling saveHTML()).
pub fn dump_children(dom: &Dom, node: NodeId, out: &mut String, attr: &mut dyn FnMut(&str) -> String) {
    for &c in &dom.nodes[node].children {
        dump(dom, c, out, attr);
    }
}

/// Serialize `node` (htmlNodeDumpFormatOutput()); `attr` maps every attribute value to its output form.
pub fn dump(dom: &Dom, node: NodeId, out: &mut String, attr: &mut dyn FnMut(&str) -> String) {
    match &dom.nodes[node].data {
        NodeData::Document | NodeData::DocumentFragment => dump_children(dom, node, out, attr),
        // htmlDtdDumpOutput()
        NodeData::DocumentType { name } => {
            out.push_str("<!DOCTYPE ");
            out.push_str(name);
            out.push('>');
        }
        NodeData::Element { name, attrs, ns_defs, .. } => {
            out.push('<');
            out.push_str(name);
            // xmlNsListDumpOutput()
            for (prefix, href) in ns_defs {
                out.push_str(" xmlns");
                if let Some(p) = prefix {
                    out.push(':');
                    out.push_str(p);
                }
                out.push_str("=\"");
                out.push_str(href);
                out.push('"');
            }
            for (k, v) in attrs {
                let value = attr(v);
                out.push(' ');
                out.push_str(k);
                if !BOOLEAN_ATTRS.iter().any(|b| b.eq_ignore_ascii_case(k)) {
                    out.push_str("=\"");
                    out.push_str(&value);
                    out.push('"');
                }
            }
            let lname = name.to_ascii_lowercase();
            if EMPTY.contains(&lname.as_str()) {
                out.push('>');
                return;
            }
            if dom.nodes[node].children.is_empty() {
                // only "li" has saveEndTag in libxml 2.10's element table
                if lname == "li" {
                    out.push('>');
                } else {
                    out.push_str("></");
                    out.push_str(name);
                    out.push('>');
                }
                return;
            }
            out.push('>');
            dump_children(dom, node, out, attr);
            out.push_str("</");
            out.push_str(name);
            out.push('>');
        }
        NodeData::Text(t) => {
            let raw = dom
                .parent(node)
                .and_then(|p| dom.tag_name(p))
                .is_some_and(|p| p.eq_ignore_ascii_case("script") || p.eq_ignore_ascii_case("style"));
            if raw {
                out.push_str(t);
            } else {
                for ch in t.chars() {
                    match ch {
                        '&' => out.push_str("&amp;"),
                        '<' => out.push_str("&lt;"),
                        '>' => out.push_str("&gt;"),
                        '\r' => out.push_str("&#13;"),
                        c => out.push(c),
                    }
                }
            }
        }
        NodeData::Comment(c) => {
            out.push_str("<!--");
            out.push_str(c);
            out.push_str("-->");
        }
        NodeData::Cdata(c) => out.push_str(c),
        NodeData::Pi { target, data } => {
            out.push_str("<?");
            out.push_str(target);
            out.push(' ');
            out.push_str(data);
            out.push('>');
        }
    }
}
