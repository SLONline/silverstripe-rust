//! `Embed\Metas` – the `<meta>` values of the document by lowercase name / property / itemprop

use crate::json::Json;

/// fetchData(): name (else property, else itemprop) => [content, …]
pub fn fetch_data(document: &crate::document::Document) -> Json {
    let mut data: Vec<(String, Json)> = vec![];
    let dom = document.dom();
    for &node in document.select("meta", &[]).nodes() {
        if !dom.is_element(node) {
            continue;
        }
        let attr = |n: &str| dom.attr(node, n).unwrap_or("").to_string();
        let mut ty = attr("name");
        if ty.is_empty() {
            ty = attr("property");
        }
        if ty.is_empty() {
            ty = attr("itemprop");
        }
        let value = attr("content");
        if !value.is_empty() && !ty.is_empty() {
            let ty = ty.to_lowercase();
            match data.iter_mut().find(|(k, _)| *k == ty) {
                Some((_, Json::List(l))) => l.push(Json::Str(value)),
                _ => data.push((ty, Json::List(vec![Json::Str(value)]))),
            }
        }
    }
    Json::Map(data)
}

/// get(...$keys): the values of the first key that has any
pub fn get(data: &Json, keys: &[&str]) -> Option<Json> {
    keys.iter().find_map(|k| data.get(k).filter(|v| !v.is_null() && !v.is_empty_array() && v.as_str() != Some("")).cloned())
}
