//! `Embed\LinkedData` – the JSON-LD of the document (`<script type="application/ld+json">`):
//! the node for the page, expanded into a graph whose values are read by dotted schema.org paths

use crate::json::Json;
use crate::json_ld;

/// fetchData(): the first ld+json node, or the one whose mainEntityOfPage is the page URL
pub fn fetch_data(document: &crate::document::Document, request_uri: &str) -> Json {
    let nodes = document.select("script", &[("type", "application/ld+json")]).str_all(None);
    let mut data = Json::Map(vec![]);
    for node in nodes {
        let Some(ldjson) = crate::json::decode(&node) else { continue };
        if !ldjson.is_array() || ldjson.is_empty_array() {
            continue;
        }
        // blocks that are objects are put into a list
        let list = if ldjson.is_list() { ldjson.values() } else { vec![ldjson] };
        for ld_node in list {
            if !ld_node.is_array() {
                continue;
            }
            if data.is_empty_array() {
                data = ld_node;
            } else if let Some(main) = ld_node.get("mainEntityOfPage") {
                let url = match main {
                    Json::Str(s) => s.clone(),
                    m if m.is_array() => m.get("@id").and_then(|i| i.as_str()).unwrap_or("").to_string(),
                    _ => String::new(),
                };
                if !url.is_empty() && url == request_uri {
                    data = ld_node;
                }
            }
        }
    }
    data
}

/// getGraph(): the expanded nodes (None when the expansion fails)
pub fn graph(data: &Json) -> Option<Vec<Json>> {
    json_ld::expand(data).ok()
}

/// get(...$keys): the first non-empty value of a dotted path in any node
pub fn get(graph: Option<&Vec<Json>>, keys: &[&str]) -> Option<Json> {
    let graph = graph?;
    for key in keys {
        let subkeys: Vec<&str> = key.split('.').collect();
        for node in graph {
            if let Some(v) = get_value(node, &subkeys) {
                let empty = matches!(&v, Json::Null | Json::Bool(false)) || v.as_str() == Some("") || v.is_empty_array();
                if !empty {
                    return Some(v);
                }
            }
        }
    }
    None
}

fn get_value(node: &Json, keys: &[&str]) -> Option<Json> {
    let mut node = node.clone();
    for key in keys {
        if node.is_array() && node.is_list() {
            node = node.values().into_iter().next().unwrap_or(Json::Null);
        }
        if !node.is_array() || node.get("@value").is_some() {
            return None;
        }
        node = node.get(&format!("http://schema.org/{key}"))?.clone();
        if node.is_list() && node.values().len() == 1 {
            node = node.values().remove(0);
        }
    }
    detect_value(&node)
}

fn detect_value(value: &Json) -> Option<Json> {
    if value.is_array() && value.is_list() {
        return Some(Json::List(value.values().iter().map(|v| detect_value(v).unwrap_or(Json::Null)).collect()));
    }
    match value {
        Json::Str(_) | Json::Int(_) | Json::Float(_) | Json::Bool(_) => Some(value.clone()),
        Json::Map(_) => {
            if let Some(inner) = value.get("@value") {
                return matches!(inner, Json::Str(_) | Json::Int(_) | Json::Float(_) | Json::Bool(_)).then(|| inner.clone());
            }
            match value.get("@id") {
                Some(Json::Str(s)) => Some(Json::Str(s.clone())),
                _ => None,
            }
        }
        _ => None,
    }
}
