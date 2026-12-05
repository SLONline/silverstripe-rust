//! `Embed\JsonLd\Expander` and `DocumentLoader` – a small JSON-LD expansion: terms and @vocab of
//! the (inline or schema.org) contexts, then the flat list of node objects. Remote contexts other
//! than schema.org are not loaded (an error, as in PHP).

use crate::json::{decode, Json};

const KEYWORDS: &[&str] = &[
    "@base", "@container", "@context", "@direction", "@graph", "@id", "@import", "@included", "@index", "@json", "@language", "@list", "@nest",
    "@none", "@prefix", "@propagate", "@protected", "@reverse", "@set", "@type", "@value", "@version", "@vocab",
];

fn is_keyword(s: &str) -> bool {
    KEYWORDS.contains(&s)
}

/// JsonLdException
#[derive(Debug, Clone, PartialEq)]
pub struct JsonLdError(pub String);

#[derive(Clone, Debug, Default)]
struct Ctx {
    vocab: Option<String>,
    language: Option<String>,
    /// term => (id, type)
    terms: Vec<(String, String, Option<String>)>,
}

impl Ctx {
    fn term(&self, name: &str) -> Option<&(String, String, Option<String>)> {
        self.terms.iter().rev().find(|(t, _, _)| t == name)
    }

    fn set_term(&mut self, name: &str, id: String, ty: Option<String>) {
        match self.terms.iter_mut().find(|(t, _, _)| t == name) {
            Some(e) => {
                e.1 = id;
                e.2 = ty;
            }
            None => self.terms.push((name.to_string(), id, ty)),
        }
    }
}

fn map(items: Vec<(&str, Json)>) -> Json {
    Json::Map(items.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
}

/// expand($data): the node objects of the expanded document
pub fn expand(data: &Json) -> Result<Vec<Json>, JsonLdError> {
    let expanded = expand_element(data, &Ctx::default())?;
    let mut nodes = vec![];
    walk_nodes(&expanded, &mut nodes);
    Ok(nodes)
}

fn value_object(value: &Json, ctx: &Ctx) -> Json {
    let mut v = vec![("@value", value.clone())];
    if let (Json::Str(_), Some(l)) = (value, ctx.language.as_ref().filter(|l| !l.is_empty())) {
        v.push(("@language", Json::Str(l.clone())));
    }
    map(v)
}

fn expand_element(element: &Json, ctx: &Ctx) -> Result<Json, JsonLdError> {
    match element {
        Json::Null => return Ok(Json::Null),
        Json::Str(_) | Json::Int(_) | Json::Float(_) | Json::Bool(_) => return Ok(value_object(element, ctx)),
        _ => {}
    }
    if element.is_list() {
        let mut out = vec![];
        for item in element.values() {
            let e = expand_element(&item, ctx)?;
            if !e.is_null() {
                out.push(e);
            }
        }
        return Ok(Json::List(out));
    }
    let mut ctx = ctx.clone();
    if let Some(c) = element.get("@context") {
        ctx = process_context(c, &ctx)?;
    }
    if let Some(value) = element.get("@value") {
        let mut v = vec![("@value", value.clone())];
        if let Some(Json::Str(l)) = element.get("@language") {
            v.push(("@language", Json::Str(l.clone())));
        } else if let (Json::Str(_), Some(l)) = (value, ctx.language.as_ref().filter(|l| !l.is_empty())) {
            v.push(("@language", Json::Str(l.clone())));
        }
        if let Some(Json::Str(t)) = element.get("@type") {
            v.push(("@type", Json::Str(expand_iri(t, &ctx, true))));
        }
        return Ok(map(v));
    }
    if let Some(l) = element.get("@list") {
        return expand_element(l, &ctx);
    }
    if let Some(s) = element.get("@set") {
        return expand_element(s, &ctx);
    }
    let mut node: Vec<(String, Json)> = vec![];
    if let Some(Json::Str(id)) = element.get("@id") {
        if !id.is_empty() {
            node.push(("@id".into(), Json::Str(expand_iri(id, &ctx, false))));
        }
    }
    if let Some(t) = element.get("@type").filter(|t| !t.is_null()) {
        let types = if t.is_array() { t.values() } else { vec![t.clone()] };
        let expanded: Vec<Json> = types.iter().filter_map(|t| t.as_str().filter(|s| !s.is_empty()).map(|s| Json::Str(expand_iri(s, &ctx, true)))).collect();
        if !expanded.is_empty() {
            node.push(("@type".into(), Json::List(expanded)));
        }
    }
    if let Some(g) = element.get("@graph").filter(|g| g.is_array()) {
        let graph = expand_element(g, &ctx)?;
        node.push(("@graph".into(), Json::List(as_list(graph))));
    }
    if let Json::Map(entries) = element {
        for (key, value) in entries {
            if key.is_empty() || is_keyword(key) || key.parse::<i64>().is_ok() {
                continue;
            }
            let property = expand_iri(key, &ctx, true);
            if property.is_empty() || is_keyword(&property) {
                continue;
            }
            let term_type = ctx.term(key).and_then(|(_, _, t)| t.clone());
            let values = expand_property_value(value, &ctx, term_type.as_deref())?;
            if values.is_empty() {
                continue;
            }
            match node.iter_mut().find(|(k, _)| *k == property) {
                Some(e) => e.1 = Json::List(values),
                None => node.push((property, Json::List(values))),
            }
        }
    }
    Ok(Json::Map(node))
}

fn expand_property_value(value: &Json, ctx: &Ctx, term_type: Option<&str>) -> Result<Vec<Json>, JsonLdError> {
    if value.is_null() {
        return Ok(vec![]);
    }
    let items = if value.is_array() && value.is_list() { value.values() } else { vec![value.clone()] };
    let mut out = vec![];
    for item in items {
        if let (Some("@id"), Json::Str(s)) = (term_type, &item) {
            if !s.is_empty() {
                out.push(map(vec![("@id", Json::Str(expand_iri(s, ctx, false)))]));
                continue;
            }
        }
        let expanded = expand_element(&item, ctx)?;
        if expanded.is_null() {
            continue;
        }
        if expanded.is_array() && expanded.is_list() {
            out.extend(expanded.values());
            continue;
        }
        out.push(expanded);
    }
    Ok(out)
}

fn process_context(context: &Json, ctx: &Ctx) -> Result<Ctx, JsonLdError> {
    match context {
        Json::Null => Ok(Ctx::default()),
        Json::Str(url) => {
            let document = load_document(url)?;
            match document.get("@context") {
                Some(c) if document.is_array() => process_context(c, ctx),
                _ => process_context(&document, ctx),
            }
        }
        Json::List(items) => {
            let mut ctx = ctx.clone();
            for item in items {
                ctx = process_context(item, &ctx)?;
            }
            Ok(ctx)
        }
        Json::Map(entries) => {
            if entries.is_empty() {
                return Ok(ctx.clone());
            }
            let mut ctx = ctx.clone();
            if let Some(vocab) = context.get("@vocab") {
                ctx.vocab = match vocab {
                    Json::Null => None,
                    Json::Str(s) if s.is_empty() => None,
                    Json::Str(s) => Some(s.clone()),
                    _ => return Err(JsonLdError("Invalid JSON-LD @vocab.".into())),
                };
            }
            if let Some(language) = context.get("@language") {
                ctx.language = language.as_str().map(str::to_string);
            }
            for (term, definition) in entries {
                if term.is_empty() || is_keyword(term) {
                    continue;
                }
                match definition {
                    Json::Str(d) if !d.is_empty() => {
                        let id = expand_iri(d, &ctx, true);
                        ctx.set_term(term, id, None);
                    }
                    Json::Map(_) | Json::List(_) => {
                        let id = match definition.get("@id") {
                            Some(Json::Str(s)) => s.clone(),
                            Some(_) => continue,
                            None => term.clone(),
                        };
                        if id.is_empty() {
                            continue;
                        }
                        let ty = definition.get("@type").and_then(|t| t.as_str()).map(str::to_string);
                        let id = expand_iri(&id, &ctx, true);
                        ctx.set_term(term, id, ty);
                    }
                    _ => {}
                }
            }
            Ok(ctx)
        }
        _ => Err(JsonLdError("Invalid JSON-LD context.".into())),
    }
}

fn expand_iri(value: &str, ctx: &Ctx, relative_to_vocab: bool) -> String {
    if value.is_empty() || is_keyword(value) {
        return value.to_string();
    }
    if let Some((_, id, _)) = ctx.term(value) {
        return id.clone();
    }
    let scheme_like = |s: &str| s.chars().next().is_some_and(|c| c.is_ascii_alphabetic()) && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '.' | '-'));
    if let Some(p) = value.find("://") {
        if scheme_like(&value[..p]) {
            return value.to_string();
        }
    }
    if let Some(colon) = value.find(':') {
        let (prefix, suffix) = (&value[..colon], &value[colon + 1..]);
        if let Some((_, id, _)) = ctx.term(prefix) {
            if !suffix.starts_with("//") {
                return format!("{id}{suffix}");
            }
        }
        if scheme_like(prefix) {
            return value.to_string();
        }
    }
    if relative_to_vocab {
        if let Some(v) = ctx.vocab.as_ref().filter(|v| !v.is_empty()) {
            return format!("{v}{value}");
        }
    }
    value.to_string()
}

fn walk_nodes(expanded: &Json, nodes: &mut Vec<Json>) {
    if !expanded.is_array() {
        return;
    }
    if expanded.is_list() {
        for item in expanded.values() {
            walk_nodes(&item, nodes);
        }
        return;
    }
    let Json::Map(entries) = expanded else { return };
    if expanded.get("@value").is_some() {
        return;
    }
    if let Some(g) = expanded.get("@graph").filter(|g| g.is_array()) {
        if entries.iter().any(|(k, _)| k != "@graph" && k != "@id" && k != "@type") {
            nodes.push(expanded.clone());
        }
        walk_nodes(g, nodes);
        return;
    }
    nodes.push(expanded.clone());
    for (key, value) in entries {
        if key == "@id" || key == "@type" {
            continue;
        }
        walk_nodes(value, nodes);
    }
}

fn as_list(value: Json) -> Vec<Json> {
    match value {
        Json::Null => vec![],
        v if v.is_array() && v.is_list() => v.values(),
        v => vec![v],
    }
}

/// DocumentLoader::loadDocument(): inline JSON, or the bundled schema.org context
fn load_document(url: &str) -> Result<Json, JsonLdError> {
    let trimmed = url.trim();
    if trimmed.starts_with('{') || trimmed.starts_with('[') {
        return decode(trimmed).ok_or_else(|| JsonLdError("Invalid JSON-LD document: Syntax error".into()));
    }
    if is_schema_org_context(trimmed) {
        return Ok(decode(r#"{"@context":{"@vocab":"http://schema.org/"}}"#).unwrap());
    }
    Err(JsonLdError("Remote JSON-LD documents are not loaded.".into()))
}

fn is_schema_org_context(url: &str) -> bool {
    let Some((scheme, rest)) = url.split_once("://") else { return false };
    let scheme = scheme.to_ascii_lowercase();
    if scheme != "http" && scheme != "https" {
        return false;
    }
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..end];
    if authority.contains('@') {
        return false;
    }
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) => (h, Some(p)),
        None => (authority, None),
    };
    if let Some(p) = port {
        let default = if scheme == "https" { "443" } else { "80" };
        if p != default {
            return false;
        }
    }
    if !["schema.org", "www.schema.org", "schema.googleapis.com"].contains(&host.to_ascii_lowercase().as_str()) {
        return false;
    }
    let path_end = rest[end..].find(['?', '#']).map(|p| end + p).unwrap_or(rest.len());
    let path = rest[end..path_end].trim_end_matches('/').to_ascii_lowercase();
    let bundled = |p: &str| p.is_empty() || p == "/docs/jsonldcontext.json" || p == "/docs/jsonldcontext.jsonld";
    if bundled(&path) {
        return true;
    }
    match path.strip_suffix(".jsonld") {
        Some(w) => bundled(w.trim_end_matches('/')),
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expands_schema_org() {
        let d = decode(r#"{"@context": "https://schema.org", "@type": "VideoObject", "name": "X", "image": {"@type": "ImageObject", "url": "https://e.com/i.jpg"}}"#).unwrap();
        let nodes = expand(&d).unwrap();
        assert_eq!(nodes.len(), 2);
        let image = nodes[0].get("http://schema.org/image").unwrap();
        assert_eq!(image.values()[0].get("http://schema.org/url").unwrap().values()[0].get("@value"), Some(&Json::Str("https://e.com/i.jpg".into())));
        assert!(expand(&decode(r#"{"@context": "https://example.com/ctx"}"#).unwrap()).is_err());
    }
}
