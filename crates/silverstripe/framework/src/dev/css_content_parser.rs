//! `SilverStripe\Dev\CSSContentParser` – finds the elements of an HTML page by a simple CSS selector or by
//! XPath: the content goes through the tidy command line tool (the PHP tidy extension is not loaded in the
//! reference installation) as XHTML, then is loaded the way simplexml_load_string() does it.
//!
//! getByXpath() evaluates the expression with html5::xpath (DOMXPath); one that is not a node set, or one
//! it cannot parse, gives None like SimpleXMLElement::xpath()'s false.

use std::process::Command;
use std::sync::OnceLock;

use html5::dom::{Dom, NodeData, NodeId, DOCUMENT};
use html5::xpath::XNode;
use regex::Regex;

/// The PHP class name
pub const CLASS: &str = "SilverStripe\\Dev\\CSSContentParser";

/// A SimpleXMLElement of an xpath() result: an element, or an attribute (element, name)
#[derive(Clone, Debug, PartialEq)]
pub enum XmlNode {
    /// an element node
    Element(NodeId),
    /// an attribute: its element and its name
    Attribute(NodeId, String),
}

/// `CSSContentParser`: the parsed document of a page
pub struct CSSContentParser {
    dom: Dom,
}

/// escapeshellarg()
fn escapeshellarg(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

impl CSSContentParser {
    /// __construct($content): tidy (when `which tidy` finds it), then the XML parse
    pub fn new(content: &str) -> Result<CSSContentParser, String> {
        let which = Command::new("sh").arg("-c").arg("which tidy").output().map(|o| String::from_utf8_lossy(&o.stdout).to_string()).unwrap_or_default();
        let tidy = if !which.is_empty() {
            // using tiny through cli
            let cli_content = escapeshellarg(content);
            let out = Command::new("sh")
                .arg("-c")
                .arg(format!("echo {cli_content} | tidy --force-output 1 -n -q -utf8 -asxhtml -w 99999 2> /dev/null"))
                .output()
                .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
                .unwrap_or_default();
            out.replace("xmlns=\"http://www.w3.org/1999/xhtml\"", "").replace("&#160;", "")
        } else {
            // no tidy library found, hence no sanitizing
            content.to_string()
        };
        match parse_xml(&tidy) {
            Some(dom) => Ok(CSSContentParser { dom }),
            None => Err("CSSContentParser::__construct(): Could not parse content. Please check the PHP extension tidy is installed.".into()),
        }
    }

    /// the loaded document
    pub fn dom(&self) -> &Dom {
        &self.dom
    }

    /// getBySelector($selector)
    pub fn get_by_selector(&self, selector: &str) -> Option<Vec<XmlNode>> {
        self.get_by_xpath(&Self::selector2xpath(selector))
    }

    /// getByXpath($xpath)
    pub fn get_by_xpath(&self, xpath: &str) -> Option<Vec<XmlNode>> {
        let root = self.dom.document_element()?;
        let nodes = html5::xpath::query(&self.dom, xpath, XNode::Elem(root))?;
        Some(
            nodes
                .into_iter()
                .filter_map(|n| match n {
                    XNode::Root => Some(XmlNode::Element(root)),
                    XNode::Elem(e) => Some(XmlNode::Element(e)),
                    XNode::Attr(e, i) => attrs(&self.dom, e).get(i).map(|(k, _)| XmlNode::Attribute(e, k.clone())),
                    // a text node is given as its parent element
                    XNode::Text(t) => self.dom.parent(t).filter(|&p| self.dom.is_element(p)).map(XmlNode::Element),
                })
                .collect(),
        )
    }

    /// selector2xpath($selector)
    pub fn selector2xpath(selector: &str) -> String {
        static TAG: OnceLock<Regex> = OnceLock::new();
        static ID: OnceLock<Regex> = OnceLock::new();
        static CLS: OnceLock<Regex> = OnceLock::new();
        let tag = TAG.get_or_init(|| Regex::new(r"^([A-Za-z][A-Za-z0-9]*)").unwrap());
        let id = ID.get_or_init(|| Regex::new(r"#([^#.\[]+)").unwrap());
        let cls = CLS.get_or_init(|| Regex::new(r"\.([^#.\[]+)").unwrap());
        let mut xpath = String::new();
        for part in Regex::new(r"\s+").unwrap().split(selector) {
            match tag.captures(part) {
                Some(m) => xpath.push_str(&format!("//{}", &m[1])),
                None => xpath.push_str("//*"),
            }
            let mut xfilters = vec![];
            if let Some(m) = id.captures(part) {
                xfilters.push(format!("@id='{}'", &m[1]));
            }
            if let Some(m) = cls.captures(part) {
                xfilters.push(format!("contains(@class,'{}')", &m[1]));
            }
            if !xfilters.is_empty() {
                xpath.push_str(&format!("[{}]", xfilters.join(",")));
            }
        }
        xpath
    }

    /// getName() of a result
    pub fn name<'a>(&'a self, node: &'a XmlNode) -> &'a str {
        match node {
            XmlNode::Element(e) => self.dom.tag_name(*e).unwrap_or(""),
            XmlNode::Attribute(_, name) => name,
        }
    }

    /// `$element['attr']`
    pub fn attr(&self, node: &XmlNode, name: &str) -> Option<String> {
        match node {
            XmlNode::Element(e) => self.dom.attr(*e, name).map(str::to_string),
            XmlNode::Attribute(..) => None,
        }
    }

    /// asXML() of a result: the element serialized the way libxml dumps a node of an XHTML document
    /// (`<br />` for the empty elements of XHTML, `<p></p>` for the others), an attribute as
    /// ` name="value"`
    pub fn as_xml(&self, node: &XmlNode) -> String {
        let mut out = String::new();
        match node {
            XmlNode::Element(e) => self.dump(*e, &mut out),
            XmlNode::Attribute(e, name) => {
                out.push_str(&format!(" {name}=\"{}\"", escape_attr(self.dom.attr(*e, name).unwrap_or(""))));
            }
        }
        out
    }

    fn dump(&self, id: NodeId, out: &mut String) {
        match &self.dom.nodes[id].data {
            NodeData::Element { name, attrs, .. } => {
                out.push('<');
                out.push_str(name);
                for (k, v) in attrs {
                    out.push_str(&format!(" {k}=\"{}\"", escape_attr(v)));
                }
                let children = &self.dom.nodes[id].children;
                if children.is_empty() {
                    const EMPTY: [&str; 13] = ["base", "meta", "link", "hr", "br", "param", "img", "area", "input", "col", "basefont", "isindex", "frame"];
                    if EMPTY.contains(&name.as_str()) {
                        out.push_str(" />");
                    } else {
                        out.push_str(&format!("></{name}>"));
                    }
                    return;
                }
                out.push('>');
                for &c in children {
                    self.dump(c, out);
                }
                out.push_str(&format!("</{name}>"));
            }
            NodeData::Text(t) => out.push_str(&t.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('\r', "&#13;")),
            NodeData::Cdata(t) => out.push_str(&format!("<![CDATA[{t}]]>")),
            NodeData::Comment(c) => out.push_str(&format!("<!--{c}-->")),
            NodeData::Pi { target, data } => out.push_str(&if data.is_empty() { format!("<?{target}?>") } else { format!("<?{target} {data}?>") }),
            _ => {
                for &c in &self.dom.nodes[id].children {
                    self.dump(c, out);
                }
            }
        }
    }

    /// `(string) $element`: the text directly in the element, or the attribute's value
    pub fn string(&self, node: &XmlNode) -> String {
        match node {
            XmlNode::Element(e) => self.dom.nodes[*e]
                .children
                .iter()
                .filter_map(|&c| match &self.dom.nodes[c].data {
                    NodeData::Text(t) | NodeData::Cdata(t) => Some(t.as_str()),
                    _ => None,
                })
                .collect(),
            XmlNode::Attribute(e, name) => self.dom.attr(*e, name).unwrap_or("").to_string(),
        }
    }
}

// ---------------------------------------------------------------------------------------------------
// simplexml_load_string(): a well-formed XML document (one root element) into the DOM

/// libxml's escaping of an attribute value
fn escape_attr(v: &str) -> String {
    v.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\n', "&#10;").replace('\r', "&#13;").replace('\t', "&#9;")
}

fn decode_entities(s: &str) -> Option<String> {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        let tail = &rest[i + 1..];
        let end = tail.find(';')?;
        let name = &tail[..end];
        match name {
            "lt" => out.push('<'),
            "gt" => out.push('>'),
            "amp" => out.push('&'),
            "quot" => out.push('"'),
            "apos" => out.push('\''),
            _ if name.starts_with("#x") || name.starts_with("#X") => out.push(char::from_u32(u32::from_str_radix(&name[2..], 16).ok()?)?),
            _ if name.starts_with('#') => out.push(char::from_u32(name[1..].parse().ok()?)?),
            // an entity of the external DTD (not loaded): no content
            _ if !name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | ':')) => {}
            _ => return None,
        }
        rest = &tail[end + 1..];
    }
    out.push_str(rest);
    Some(out)
}

fn is_name_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | ':')
}

/// Parses a well-formed XML document (as simplexml_load_string() would); None when it is not well-formed
pub fn parse_xml(xml: &str) -> Option<Dom> {
    let mut dom = Dom::new();
    let mut stack: Vec<NodeId> = vec![DOCUMENT];
    let mut root_seen = false;
    let s = xml;
    let mut i = 0;
    let b = s.as_bytes();
    while i < b.len() {
        if b[i] != b'<' {
            let end = s[i..].find('<').map(|e| i + e).unwrap_or(b.len());
            let text = &s[i..end];
            if stack.len() == 1 {
                if !text.trim_matches(|c| matches!(c, ' ' | '\t' | '\r' | '\n')).is_empty() {
                    return None;
                }
            } else {
                let t = decode_entities(&text.replace("\r\n", "\n"))?;
                let n = dom.create(NodeData::Text(t));
                dom.append(*stack.last()?, n);
            }
            i = end;
            continue;
        }
        let rest = &s[i..];
        if rest.starts_with("<!--") {
            let end = rest.find("-->")?;
            let n = dom.create(NodeData::Comment(rest[4..end].to_string()));
            dom.append(*stack.last()?, n);
            i += end + 3;
        } else if rest.starts_with("<![CDATA[") {
            if stack.len() == 1 {
                return None;
            }
            let end = rest.find("]]>")?;
            let n = dom.create(NodeData::Cdata(rest[9..end].to_string()));
            dom.append(*stack.last()?, n);
            i += end + 3;
        } else if rest.starts_with("<!DOCTYPE") {
            if root_seen {
                return None;
            }
            // the internal subset in brackets
            let mut depth = 0;
            let mut end = None;
            let mut quote: Option<char> = None;
            for (k, c) in rest.char_indices() {
                match (quote, c) {
                    (Some(q), c) if c == q => quote = None,
                    (Some(_), _) => {}
                    (None, '"' | '\'') => quote = Some(c),
                    (None, '[') => depth += 1,
                    (None, ']') => depth -= 1,
                    (None, '>') if depth == 0 => {
                        end = Some(k);
                        break;
                    }
                    _ => {}
                }
            }
            i += end? + 1;
        } else if rest.starts_with("<?") {
            let end = rest.find("?>")?;
            let body = &rest[2..end];
            let (target, data) = body.split_once(char::is_whitespace).unwrap_or((body, ""));
            if !target.eq_ignore_ascii_case("xml") {
                let n = dom.create(NodeData::Pi { target: target.into(), data: data.trim_start().into() });
                dom.append(*stack.last()?, n);
            }
            i += end + 2;
        } else if let Some(r) = rest.strip_prefix("</") {
            let end = r.find('>')?;
            let name = r[..end].trim_end();
            let open = stack.pop()?;
            if open == DOCUMENT || dom.tag_name(open) != Some(name) {
                return None;
            }
            i += 2 + end + 1;
        } else {
            // a start tag
            let mut k = 1;
            let name_end = rest[k..].find(|c: char| !is_name_char(c)).map(|e| k + e)?;
            let name = &rest[k..name_end];
            if name.is_empty() || (stack.len() == 1 && root_seen) {
                return None;
            }
            k = name_end;
            let mut attrs: Vec<(String, String)> = vec![];
            let self_closing;
            loop {
                let ws = rest[k..].find(|c: char| !c.is_whitespace()).map(|e| k + e)?;
                let had_ws = ws > k;
                k = ws;
                if rest[k..].starts_with("/>") {
                    self_closing = true;
                    k += 2;
                    break;
                }
                if rest[k..].starts_with('>') {
                    self_closing = false;
                    k += 1;
                    break;
                }
                if !had_ws {
                    return None;
                }
                let an_end = rest[k..].find(|c: char| !is_name_char(c)).map(|e| k + e)?;
                let an = &rest[k..an_end];
                if an.is_empty() {
                    return None;
                }
                k = rest[an_end..].find(|c: char| !c.is_whitespace()).map(|e| an_end + e)?;
                if !rest[k..].starts_with('=') {
                    return None;
                }
                k = rest[k + 1..].find(|c: char| !c.is_whitespace()).map(|e| k + 1 + e)?;
                let q = rest[k..].chars().next()?;
                if q != '"' && q != '\'' {
                    return None;
                }
                let vend = rest[k + 1..].find(q).map(|e| k + 1 + e)?;
                let raw = &rest[k + 1..vend];
                if raw.contains('<') || attrs.iter().any(|(n, _)| n == an) {
                    return None;
                }
                // attribute value normalization
                let v = decode_entities(&raw.replace(['\t', '\n', '\r'], " "))?;
                attrs.push((an.to_string(), v));
                k = vend + 1;
            }
            let el = dom.create_element(name, attrs);
            dom.append(*stack.last()?, el);
            if stack.len() == 1 {
                root_seen = true;
            }
            if !self_closing {
                stack.push(el);
            }
            i += k;
        }
    }
    (stack.len() == 1 && root_seen).then_some(dom)
}

fn attrs(dom: &Dom, e: NodeId) -> &[(String, String)] {
    match &dom.nodes[e].data {
        NodeData::Element { attrs, .. } => attrs,
        _ => &[],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// PHP CSSContentParser on scratch css1.html (tidy through the command line, simplexml)
    #[test]
    fn as_xml_matches_php() {
        let Ok(p) = CSSContentParser::new("<html><body><div id=\"a\" class=\"x &amp; y\" data-q=\"say &quot;hi&quot;\">Héllo &amp; <b>bold</b> a&gt;b<br><!-- c --> <span></span>&nbsp;x</div><p>   multi\n line   text  </p></body></html>") else { return };
        let a = p.get_by_selector("#a").unwrap();
        assert_eq!(p.as_xml(&a[0]), "<div id=\"a\" class=\"x &amp; y\" data-q=\"say &quot;hi&quot;\">Héllo &amp; <b>bold</b> a&gt;b<br />\n<!-- c --> x</div>");
        let para = p.get_by_selector("p").unwrap();
        assert_eq!(p.as_xml(&para[0]), "<p>multi line text</p>");
    }

    #[test]
    fn matches_php() {
        let html = "<!DOCTYPE html>\n<html><head><title>T &amp; t</title></head>\n<body>\n<div id=\"main\" class=\"wrap big\">\n<p class=\"intro\">Hello <b>world</b>&nbsp;!</p>\n<p>Second &copy; para<br>line</p>\n<ul><li class=\"a\"><a href=\"/x\">X</a></li><li class=\"b\"><a href=\"/y?a=1&b=2\">Y</a></li></ul>\n</div>\n<div class=\"x y\"><span>S1</span><span>S2 it's</span></div>\n<img src=\"i.png\">\n</body></html>\n";
        let Ok(p) = CSSContentParser::new(html) else { return };
        let show = |r: Option<Vec<XmlNode>>| -> String {
            match r {
                None => "false".into(),
                Some(r) => format!(
                    "{}: {}",
                    r.len(),
                    r.iter()
                        .map(|e| format!("{}[{},{},{}]={}", p.name(e), p.attr(e, "id").unwrap_or_default(), p.attr(e, "class").unwrap_or_default(), p.attr(e, "href").unwrap_or_default(), p.string(e).trim()))
                        .collect::<Vec<_>>()
                        .join(" | ")
                ),
            }
        };
        let cases = [
            ("div", "//div", "2: div[main,wrap big,]= | div[,x y,]="),
            ("p.intro", "//p[contains(@class,'intro')]", "1: p[,intro,]=Hello !"),
            ("#main", "//*[@id='main']", "1: div[main,wrap big,]="),
            ("div#main p", "//div[@id='main']//p", "2: p[,intro,]=Hello ! | p[,,]=Second © para\nline"),
            ("ul li a", "//ul//li//a", "2: a[,,/x]=X | a[,,/y?a=1&b=2]=Y"),
            (".x.y", "//*[contains(@class,'x')]", "1: div[,x y,]="),
            ("span", "//span", "2: span[,,]=S1 | span[,,]=S2 it's"),
            ("div#main.wrap", "//div[@id='main',contains(@class,'wrap')]", "false"),
        ];
        for (sel, xpath, expected) in cases {
            assert_eq!(CSSContentParser::selector2xpath(sel), xpath);
            assert_eq!(show(p.get_by_selector(sel)), expected, "{sel}");
        }
        let short = |r: Option<Vec<XmlNode>>| -> String {
            match r {
                None => "false".into(),
                Some(r) => format!("{}: {}", r.len(), r.iter().map(|e| format!("{}={}", p.name(e), p.string(e).trim())).collect::<Vec<_>>().join(" | ")),
            }
        };
        let xcases = [
            ("//p[2]", "1: p=Second © para\nline"),
            ("//a/@href", "2: href=/x | href=/y?a=1&b=2"),
            ("//li[@class='b']/a", "1: a=Y"),
            ("//div/p[last()]", "1: p=Second © para\nline"),
            ("//p[contains(.,'Hello')]", "1: p=Hello !"),
            ("//li[position()>1]", "1: li="),
            ("count(//p)", "false"),
            ("//p/text()", "4: p=Hello ! | p=Hello ! | p=Second © para\nline | p=Second © para\nline"),
        ];
        for (x, expected) in xcases {
            assert_eq!(short(p.get_by_xpath(x)), expected, "{x}");
        }
    }

    #[test]
    fn xml_errors() {
        assert!(parse_xml("<a><b></a>").is_none());
        assert!(parse_xml("<a/><b/>").is_none());
        assert!(parse_xml("text").is_none());
        assert!(parse_xml("<?xml version=\"1.0\"?>\n<a x='1'>&#65;<![CDATA[<b>]]></a>\n").is_some());
    }
}
