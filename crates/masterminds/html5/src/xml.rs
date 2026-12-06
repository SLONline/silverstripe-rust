//! A well-formed XML document (one root element) into the DOM: the part of libxml's xmlReadMemory()
//! (DOMDocument::loadXML(), simplexml_load_string()) without recovery – a malformed document gives None.
//! The same parser as SilverStripe's CSSContentParser uses.

use super::dom::{Dom, NodeData, NodeId, DOCUMENT};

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

/// Parses a well-formed XML document (`None` when it is not one).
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

