//! `Embed\OEmbed` – the oEmbed data of the page: the endpoint from the document's
//! `<link rel="alternate" type="…+oembed">`, else from the known providers
//! (`resources/oembed.php`), fetched as JSON or XML

use std::sync::OnceLock;

use regex::Regex;

use crate::extractor::Extractor;
use crate::http::uri::{http_build_query, parse_str, Uri};
use crate::http::HttpError;
use crate::json::Json;

/// The compiled provider patterns
fn providers() -> &'static Vec<(&'static str, Vec<Regex>)> {
    static P: OnceLock<Vec<(&'static str, Vec<Regex>)>> = OnceLock::new();
    P.get_or_init(|| {
        crate::resources::oembed::PROVIDERS
            .iter()
            .map(|(e, pats)| (*e, pats.iter().filter_map(|p| Regex::new(&format!("(?i){p}")).ok()).collect()))
            .collect()
    })
}

/// searchEndpoint(): the endpoint of the first provider with a matching pattern
pub fn search_endpoint(url: &str) -> Option<&'static str> {
    providers().iter().find(|(_, pats)| pats.iter().any(|r| r.is_match(url))).map(|(e, _)| *e)
}

/// The fetched data, the endpoint and the defaults (`url` when the initial URL gave the endpoint)
pub struct OEmbedData {
    /// The oEmbed data.
    pub data: Json,
    /// The endpoint it was fetched from, if any.
    pub endpoint: Option<Uri>,
}

/// getOembedQueryParameters($url): url, format=json and the `oembed:query_parameters` setting
fn query_parameters(extractor: &Extractor, url: &str) -> Vec<(String, String)> {
    let mut q = vec![("url".to_string(), url.to_string()), ("format".to_string(), "json".to_string())];
    merge(&mut q, extractor.query_parameters_setting());
    q
}

/// array_merge() of string-keyed pairs
fn merge(base: &mut Vec<(String, String)>, extra: Vec<(String, String)>) {
    for (k, v) in extra {
        match base.iter_mut().find(|(x, _)| *x == k) {
            Some(e) => e.1 = v,
            None => base.push((k, v)),
        }
    }
}

/// fetchData()
pub fn fetch_data(extractor: &Extractor) -> Result<OEmbedData, HttpError> {
    let mut defaults: Vec<(String, Json)> = vec![];
    let Some(endpoint) = detect_endpoint(extractor, &mut defaults) else {
        return Ok(OEmbedData { data: Json::Map(vec![]), endpoint: None });
    };
    let crawler = extractor.get_crawler();
    let request = crawler.create_request("GET", endpoint.clone());
    let response = match crawler.send_request(&request) {
        Ok(r) => r,
        Err(HttpError::Blocked { .. }) => return Ok(OEmbedData { data: Json::Map(vec![]), endpoint: Some(endpoint) }),
        Err(e) => return Err(e),
    };
    let body = response.body_string();
    let data = if is_xml(&endpoint) { extract_xml(&body, &defaults) } else { extract_json(&body, &defaults) };
    Ok(OEmbedData { data, endpoint: Some(endpoint) })
}

fn detect_endpoint(extractor: &Extractor, defaults: &mut Vec<(String, Json)>) -> Option<Uri> {
    let document = extractor.get_document();
    let types = ["application/json+oembed", "text/json+oembed", "application/xml+oembed", "text/xml+oembed"];
    let endpoint = types.iter().find_map(|t| document.link_href("alternate", &[("type", t)]).and_then(|h| extractor.resolve_uri(&h)));
    let Some(endpoint) = endpoint else {
        return detect_endpoint_from_providers(extractor, defaults);
    };
    // Add configured OEmbed query parameters
    let mut query = parse_str(endpoint.get_query());
    merge(&mut query, extractor.query_parameters_setting());
    Some(endpoint.with_query(&http_build_query(&query)))
}

fn detect_endpoint_from_providers(extractor: &Extractor, defaults: &mut Vec<(String, Json)>) -> Option<Uri> {
    let url = extractor.get_uri().to_string();
    if let Some(e) = detect_endpoint_from_url(extractor, &url) {
        return Some(e);
    }
    let initial = extractor.get_request().get_uri().to_string();
    if initial != url {
        if let Some(e) = detect_endpoint_from_url(extractor, &initial) {
            defaults.push(("url".into(), Json::Str(initial)));
            return Some(e);
        }
    }
    None
}

fn detect_endpoint_from_url(extractor: &Extractor, url: &str) -> Option<Uri> {
    let endpoint = search_endpoint(url).filter(|e| !e.is_empty())?;
    let uri = extractor.get_crawler().create_uri(endpoint).ok()?;
    Some(uri.with_query(&http_build_query(&query_parameters(extractor, url))))
}

/// isXML(): an .xml path or format=xml
fn is_xml(uri: &Uri) -> bool {
    let path = uri.get_path();
    let file = path.rsplit('/').next().unwrap_or("");
    if file.rsplit_once('.').is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("xml")) {
        return true;
    }
    parse_str(uri.get_query()).iter().any(|(k, v)| k == "format" && v.eq_ignore_ascii_case("xml"))
}

/// `$data + $this->defaults`
fn with_defaults(mut data: Vec<(String, Json)>, defaults: &[(String, Json)]) -> Json {
    for (k, v) in defaults {
        if !data.iter().any(|(x, _)| x == k) {
            data.push((k.clone(), v.clone()));
        }
    }
    Json::Map(data)
}

fn extract_json(json: &str, defaults: &[(String, Json)]) -> Json {
    match crate::json::decode(json) {
        Some(Json::Map(m)) => with_defaults(m, defaults),
        Some(Json::List(l)) => with_defaults(l.into_iter().enumerate().map(|(i, v)| (i.to_string(), v)).collect(), defaults),
        _ => Json::Map(vec![]),
    }
}

/// extractXML(): the text of the root's child elements
fn extract_xml(xml: &str, defaults: &[(String, Json)]) -> Json {
    static DOCTYPE: OnceLock<Regex> = OnceLock::new();
    let cleaned = DOCTYPE.get_or_init(|| Regex::new(r"(?i)^<!DOCTYPE[^>]*>").unwrap()).replacen(xml, 1, "");
    let mut data: Vec<(String, Json)> = vec![];
    // the root element
    let Some(root_start) = find_root(&cleaned) else { return Json::Map(vec![]) };
    let mut rest = &cleaned[root_start..];
    let Some(gt) = rest.find('>') else { return Json::Map(vec![]) };
    rest = &rest[gt + 1..];
    while let Some(lt) = rest.find('<') {
        rest = &rest[lt + 1..];
        if rest.starts_with('/') {
            break;
        }
        if rest.starts_with('!') || rest.starts_with('?') {
            continue;
        }
        let name_end = rest.find(|c: char| c.is_whitespace() || c == '>' || c == '/').unwrap_or(rest.len());
        let name = rest[..name_end].to_string();
        let Some(gt) = rest.find('>') else { break };
        if rest[..gt].ends_with('/') {
            rest = &rest[gt + 1..];
            set(&mut data, name, String::new());
            continue;
        }
        rest = &rest[gt + 1..];
        let close = format!("</{name}");
        let Some(end) = rest.find(&close) else { break };
        let inner = &rest[..end];
        let mut value = xml_text(inner).trim().to_string();
        if value.len() >= 12 && value[..9].eq_ignore_ascii_case("<![CDATA[") {
            value = value[9..value.len() - 3].to_string();
        }
        set(&mut data, name, value);
        rest = &rest[end..];
        rest = rest.find('>').map(|p| &rest[p + 1..]).unwrap_or("");
    }
    if data.is_empty() { Json::Map(vec![]) } else { with_defaults(data, defaults) }
}

fn set(data: &mut Vec<(String, Json)>, name: String, value: String) {
    match data.iter_mut().find(|(k, _)| *k == name) {
        Some(e) => e.1 = Json::Str(value),
        None => data.push((name, Json::Str(value))),
    }
}

fn find_root(xml: &str) -> Option<usize> {
    let mut i = 0;
    while let Some(p) = xml[i..].find('<') {
        let at = i + p;
        let next = xml[at + 1..].chars().next()?;
        if next == '?' || next == '!' {
            i = at + 1;
            continue;
        }
        return Some(at);
    }
    None
}

/// (string) of a SimpleXMLElement: its text, CDATA sections unwrapped, entities decoded
fn xml_text(inner: &str) -> String {
    let mut out = String::new();
    let mut rest = inner;
    while !rest.is_empty() {
        if let Some(r) = rest.strip_prefix("<![CDATA[") {
            let end = r.find("]]>").unwrap_or(r.len());
            out.push_str(&r[..end]);
            rest = r.get(end + 3..).unwrap_or("");
        } else if rest.starts_with('<') {
            let end = rest.find('>').map(|p| p + 1).unwrap_or(rest.len());
            rest = &rest[end..];
        } else {
            let end = rest.find('<').unwrap_or(rest.len());
            out.push_str(&xml_entities(&rest[..end]));
            rest = &rest[end..];
        }
    }
    out
}

fn xml_entities(s: &str) -> String {
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn providers_match() {
        assert_eq!(search_endpoint("https://www.youtube.com/watch?v=abc"), Some("https://www.youtube.com/oembed"));
        assert_eq!(search_endpoint("https://vimeo.com/123"), Some("https://vimeo.com/api/oembed.json"));
        assert_eq!(search_endpoint("https://example.com/x"), None);
        let x = extract_xml("<?xml version=\"1.0\"?><oembed><type>video</type><html>&lt;iframe&gt;</html><t><![CDATA[a & b]]></t></oembed>", &[]);
        assert_eq!(x.get("type"), Some(&Json::Str("video".into())));
        assert_eq!(x.get("html"), Some(&Json::Str("<iframe>".into())));
        assert_eq!(x.get("t"), Some(&Json::Str("a & b".into())));
    }
}
