//! Rust side of tools/html5-compare.sh: the output of tools/html5-php.php for each case line
//! (`<JSON options>\t<JSON HTML>`): HTML5::saveHTML(), getErrors() and, for documents parsed
//! with disable_html_ns, DOMDocument::saveHTML() of the root element's children.

use masterminds_html5::{HTML5, Options, libxml};

fn main() {
    let path = std::env::args().nth(1).expect("usage: html5-cases <cases file>");
    let cases = std::fs::read_to_string(path).expect("cases file");
    for line in cases.split('\n') {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let (opts, html) = line.split_once('\t').expect("tab");
        let o: serde_json::Value = serde_json::from_str(opts).expect("options");
        let input: String = serde_json::from_str(html).expect("html");
        println!("=== {line}");
        let flag = |k: &str| o.get(k).and_then(|v| v.as_bool()).unwrap_or(false);
        let options = Options {
            encode_entities: flag("encode_entities"),
            disable_html_ns: flag("disable_html_ns"),
            xml_namespaces: flag("xmlNamespaces"),
            implicit_namespaces: o
                .get("implicit_namespaces")
                .and_then(|v| v.as_object())
                .map(|m| m.iter().map(|(k, v)| (k.clone(), v.as_str().unwrap_or("").to_string())).collect())
                .unwrap_or_default(),
            encoding: o.get("encoding").and_then(|v| v.as_str()).map(str::to_string),
        };
        let fragment = flag("fragment");
        let mut html5 = HTML5::new(options.clone());
        let (dom, root) = if fragment {
            html5.load_html_fragment(&input, None)
        } else {
            (html5.load_html(&input, None), masterminds_html5::dom::DOCUMENT)
        };
        println!("H5 {}", serde_json::to_string(&html5.save_html(&dom, root, None)).unwrap());
        println!("ERR {}", serde_json::to_string(html5.get_errors()).unwrap());
        if !fragment && options.disable_html_ns {
            let mut out = String::new();
            if let Some(r) = dom.document_element() {
                libxml::dump_children(&dom, r, &mut out, &mut escape_attr);
            }
            println!("LIBXML {}", serde_json::to_string(&out).unwrap());
        }
    }
}

/// libxml's attribute value escaping in htmlAttrDumpOutput() (HTMLValue swaps the values for
/// placeholders, so the library dumper leaves them as they are)
fn escape_attr(v: &str) -> String {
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
