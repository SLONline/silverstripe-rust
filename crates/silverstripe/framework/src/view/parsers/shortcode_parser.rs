//! SilverStripe\View\Parsers\ShortcodeParser (error_behavior = LEAVE)

use std::sync::OnceLock;

use regex::Regex;

use super::html_value::HtmlValue;
use html5::dom::{NodeData, NodeId, DOCUMENT};

/// Ordered attribute map (PHP array semantics: overwrite keeps position)
pub type Attrs = Vec<(String, String)>;

/// The value of attribute `name`, if set.
pub fn attr<'a>(attrs: &'a Attrs, name: &str) -> Option<&'a str> {
    attrs.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
}

/// The registered shortcode callbacks.
pub trait ShortcodeHandlers {
    /// Whether a callback is registered for shortcode `name`.
    fn registered(&self, name: &str) -> bool;
    /// Returns the replacement (None = PHP null)
    fn call(&self, parser: &ShortcodeParser, name: &str, attrs: &Attrs, content: &str) -> Option<String>;
}

/// `ShortcodeParser`: replaces shortcodes in content with their callbacks' output (unknown shortcodes are left as they are).
pub struct ShortcodeParser<'a> {
    /// the registered shortcode callbacks
    pub handlers: &'a dyn ShortcodeHandlers,
}

/// A shortcode tag found in the content (an open tag, or an open/close pair after clustering).
#[derive(Clone, Debug)]
pub struct Tag {
    /// the whole matched tag text
    pub text: String,
    s: i64,
    e: i64,
    /// the shortcode name of the open tag
    pub open: String,
    close: String,
    /// the tag's attributes
    pub attrs: Attrs,
    /// the content between the open and close tag
    pub content: String,
    escaped: bool,
}

const MARKER_CLASS: &str = "--ss-shortcode-marker";

const BLOCK_LEVEL: &[&str] = &[
    "address", "article", "aside", "audio", "blockquote", "canvas", "dd", "div", "dl", "fieldset", "figcaption", "figure",
    "footer", "form", "h1", "h2", "h3", "h4", "h5", "h6", "header", "hgroup", "ol", "output", "p", "pre", "section", "table",
    "ul",
];

// PCRE (non-UTF) \s and \w
const ATTRRX: &str = r#"([^ \t\n\x0B\x0C\r/'"=,]+)[ \t\n\x0B\x0C\r]*=[ \t\n\x0B\x0C\r]*(?:(?:'([^']*)')|(?:"([^"]*)")|([^ \t\n\x0B\x0C\r,\]]+))"#;

fn attrrx() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(ATTRRX).unwrap())
}

fn tagrx() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        let ws = r"[ \t\n\x0B\x0C\r,]*";
        Regex::new(&format!(
            r#"<(?P<element>(?:"[^"]*"['"]*|'[^']*'['"]*|[^'">])+)>|(?P<oesc>\[?)\[(?P<open>[A-Za-z0-9_]+){ws}(?P<attrs>(?:{ATTRRX}{ws})*)/?\](?P<cesc1>\]?)|\[/(?P<close>[A-Za-z0-9_]+)\](?P<cesc2>\]?)"#
        ))
        .unwrap()
    })
}

fn marker_rx() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(r#"(?i)<img[^>]+class="--ss-shortcode-marker"[^>]+data-tagid="([^"]+)"[^>]*>"#).unwrap()
    })
}

/// PHP empty() for strings
fn php_empty(s: &str) -> bool {
    s.is_empty() || s == "0"
}

/// PHP 8 loose string comparison (`==`)
fn php_loose_eq(a: &str, b: &str) -> bool {
    match (php_numeric(a), php_numeric(b)) {
        (Some(x), Some(y)) => x == y,
        _ => a == b,
    }
}

/// is_numeric()
pub fn php_numeric(s: &str) -> Option<f64> {
    let t = s.trim_start_matches([' ', '\t', '\n', '\r', '\x0B', '\x0C']).trim_end_matches([' ', '\t', '\n', '\r', '\x0B', '\x0C']);
    if t.is_empty() || !t.bytes().all(|c| c.is_ascii_digit() || matches!(c, b'.' | b'e' | b'E' | b'+' | b'-')) {
        return None;
    }
    t.parse::<f64>().ok().filter(|f| f.is_finite())
}

/// substr() on bytes with PHP 8 semantics
fn substr(s: &[u8], start: i64, len: Option<i64>) -> Vec<u8> {
    let n = s.len() as i64;
    let mut st = if start < 0 { (n + start).max(0) } else { start };
    if st > n {
        st = n;
    }
    let end = match len {
        None => n,
        Some(l) if l < 0 => (n + l).max(st),
        Some(l) => (st + l).min(n),
    };
    if end <= st {
        return vec![];
    }
    s[st as usize..end as usize].to_vec()
}

/// xmlNodeSetContent() on an attribute followed by reading its value: entity references are
/// parsed (predefined + character references), unknown ones read back as empty, an unterminated one
/// empties the value.
fn xml_attr_content(v: &str) -> String {
    let b = v.as_bytes();
    let mut out: Vec<u8> = vec![];
    let mut i = 0;
    while i < b.len() {
        if b[i] != b'&' {
            out.push(b[i]);
            i += 1;
            continue;
        }
        if b.get(i + 1) == Some(&b'#') {
            let (hex, mut j) = if matches!(b.get(i + 2), Some(b'x')) { (true, i + 3) } else { (false, i + 2) };
            let mut val: u32 = 0;
            let mut ok = true;
            while j < b.len() && b[j] != b';' {
                let d = if hex { (b[j] as char).to_digit(16) } else { (b[j] as char).to_digit(10) };
                match d {
                    Some(d) => val = val.saturating_mul(if hex { 16 } else { 10 }).saturating_add(d),
                    None => {
                        ok = false;
                        break;
                    }
                }
                j += 1;
            }
            if j < b.len() && b[j] == b';' {
                j += 1;
            }
            if ok {
                if let Some(c) = char::from_u32(val).filter(|_| val != 0) {
                    out.extend_from_slice(c.to_string().as_bytes());
                }
            }
            i = j;
            continue;
        }
        // an entity name must end with ';' (libxml "unterminated entity reference": the whole value is lost)
        let semi = b[i + 1..].iter().position(|&c| !(c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-' | b'.' | b':') || c >= 0x80)).unwrap_or(b.len() - i - 1);
        if b.get(i + 1 + semi) != Some(&b';') {
            return String::new();
        }
        let name = &b[i + 1..i + 1 + semi];
        match name {
            b"lt" => out.push(b'<'),
            b"gt" => out.push(b'>'),
            b"amp" => out.push(b'&'),
            b"apos" => out.push(b'\''),
            b"quot" => out.push(b'"'),
            _ => {}
        }
        i += semi + 2;
    }
    String::from_utf8_lossy(&out).into_owned()
}

impl ShortcodeParser<'_> {
    /// getShortcodeReplacementText()
    fn replacement(&self, tag: &Tag) -> Option<String> {
        if !self.handlers.registered(&tag.open) {
            return Some(tag.text.clone());
        }
        self.handlers.call(self, &tag.open, &tag.attrs, &tag.content)
    }

    /// extractTags()
    pub fn extract_tags(&self, content: &str) -> Vec<Tag> {
        let mut tags: Vec<Option<Tag>> = vec![];
        for m in tagrx().captures_iter(content) {
            let g = |n: &str| m.name(n).map(|x| x.as_str()).unwrap_or("");
            if php_empty(g("open")) && php_empty(g("close")) {
                continue;
            }
            let mut attrs: Attrs = vec![];
            if !php_empty(g("attrs")) {
                for a in attrrx().captures_iter(g("attrs")) {
                    // array_values(array_filter($attr)) – drops "" and "0"
                    let parts: Vec<&str> = (0..5)
                        .filter_map(|i| a.get(i).map(|x| x.as_str()))
                        .filter(|p| !php_empty(p))
                        .skip(1)
                        .collect();
                    let name = parts.first().copied().unwrap_or("").to_string();
                    let value = parts.get(1).copied().unwrap_or("").to_string();
                    match attrs.iter_mut().find(|(k, _)| *k == name) {
                        Some(x) => x.1 = value,
                        None => attrs.push((name, value)),
                    }
                }
            }
            let whole = m.get(0).unwrap();
            tags.push(Some(Tag {
                text: whole.as_str().to_string(),
                s: whole.start() as i64,
                e: whole.end() as i64,
                open: g("open").to_string(),
                close: g("close").to_string(),
                attrs,
                content: String::new(),
                escaped: !php_empty(g("oesc")) || !php_empty(g("cesc1")) || !php_empty(g("cesc2")),
            }));
        }

        // cluster open/close pairs
        let bytes = content.as_bytes();
        let mut i = tags.len();
        while i > 0 {
            i -= 1;
            let Some(close) = tags[i].clone() else { continue };
            if php_empty(&close.close) || i == 0 {
                continue;
            }
            let Some(mut open) = tags[i - 1].clone() else { continue };
            if php_empty(&open.open) || !php_loose_eq(&close.close, &open.open) {
                continue;
            }
            let mut close = close;
            if close.escaped {
                if !open.escaped {
                    close.e -= 1;
                    close.escaped = false;
                }
            } else if open.escaped {
                open.s += 1;
                open.escaped = false;
            }
            open.text = String::from_utf8_lossy(&substr(bytes, open.s, Some(close.e - open.s))).into_owned();
            open.content = String::from_utf8_lossy(&substr(bytes, open.e, Some(close.s - open.e))).into_owned();
            open.e = close.e;
            tags[i - 1] = Some(open);
            tags[i] = None;
        }

        tags.into_iter().flatten().filter(|t| self.handlers.registered(&t.open)).collect()
    }

    /// replaceTagsWithText()
    fn replace_tags_with_text(&self, content: &[u8], tags: &[Tag], generator: &mut dyn FnMut(usize, &Tag) -> String) -> Vec<u8> {
        let mut out: Vec<u8> = vec![];
        let mut li: Option<i64> = None;
        for i in (0..tags.len()).rev() {
            let t = &tags[i];
            let tail = match li {
                None => substr(content, t.e, None),
                Some(li) => substr(content, t.e, Some(li - t.e)),
            };
            let mut piece = if t.escaped {
                substr(content, t.s + 1, Some(t.e - t.s - 2))
            } else {
                generator(i, t).into_bytes()
            };
            piece.extend_from_slice(&tail);
            piece.extend_from_slice(&out);
            out = piece;
            li = Some(t.s);
        }
        let mut res = substr(content, 0, Some(tags[0].s));
        res.extend_from_slice(&out);
        res
    }

    /// parse()
    pub fn parse(&self, content: &str) -> String {
        if content.trim_matches([' ', '\t', '\n', '\r', '\0', '\x0B']).is_empty() || !content.contains('[') {
            return content.to_string();
        }
        // replaceElementTagsWithMarkers()
        let tags = self.extract_tags(content);
        let content = if tags.is_empty() {
            content.to_string()
        } else {
            let r = self.replace_tags_with_text(content.as_bytes(), &tags, &mut |idx, _| {
                format!("<img class=\"{MARKER_CLASS}\" data-tagid=\"{idx}\" />")
            });
            String::from_utf8_lossy(&r).into_owned()
        };
        let mut hv = HtmlValue::new(&content);

        // replaceAttributeTagsWithContent()
        let all = hv.dom.descendants(DOCUMENT);
        for &n in &all {
            let NodeData::Element { attrs, .. } = &hv.dom.nodes[n].data else { continue };
            let attrs = attrs.clone();
            for (k, v) in attrs {
                if !(v.contains('[') && v.contains(']')) {
                    continue;
                }
                let atags = self.extract_tags(&v);
                if atags.is_empty() {
                    continue;
                }
                let escaped = crate::view::value::raw2xml(&v);
                let r = self.replace_tags_with_text(escaped.as_bytes(), &atags, &mut |_, t| {
                    self.replacement(t).unwrap_or_default()
                });
                let nv = xml_attr_content(&String::from_utf8_lossy(&r));
                hv.dom.set_attr(n, &k, &nv);
            }
        }

        // element scoped markers
        let markers: Vec<NodeId> = all
            .iter()
            .copied()
            .filter(|&n| hv.dom.tag_name(n) == Some("img") && hv.dom.attr(n, "class") == Some(MARKER_CLASS))
            .collect();
        // findParentsForMarkers()
        let parents: Vec<NodeId> = markers
            .iter()
            .map(|&m| {
                let mut p = m;
                loop {
                    p = hv.dom.parent(p).unwrap_or(DOCUMENT);
                    match hv.dom.tag_name(p) {
                        Some(name) if !BLOCK_LEVEL.contains(&name.to_ascii_lowercase().as_str()) => continue,
                        _ => break,
                    }
                }
                p
            })
            .collect();
        for (mi, &marker) in markers.iter().enumerate() {
            let Some(tag) = hv.dom.attr(marker, "data-tagid").and_then(|v| v.parse::<usize>().ok()).and_then(|i| tags.get(i)) else {
                continue;
            };
            let parent = parents[mi];
            let class = match super::shortcode_parser::attr(&tag.attrs, "location") {
                Some(l) if !php_empty(l) => Some(l),
                _ => attr(&tag.attrs, "class").filter(|c| !php_empty(c)),
            };
            // BEFORE for left/right; SPLIT (center/leftAlone) is disabled in SS (issue 5987)
            if matches!(class, Some("left") | Some("right")) {
                if let Some(pp) = hv.dom.parent(parent) {
                    hv.dom.insert_before(pp, marker, parent);
                }
            }
            // replaceMarkerWithContent()
            let content = self.replacement(tag).unwrap_or_default();
            if !php_empty(&content) {
                let parsed = HtmlValue::new(&content);
                if let Some(body) = parsed.body() {
                    let p = hv.dom.parent(marker).unwrap_or(DOCUMENT);
                    let next = hv.dom.next_sibling(marker);
                    for &c in &parsed.dom.nodes[body].children {
                        let imported = hv.dom.import(&parsed.dom, c);
                        match next {
                            Some(nx) => hv.dom.insert_before(p, imported, nx),
                            None => hv.dom.append(p, imported),
                        }
                    }
                }
            }
            hv.dom.detach(marker);
        }

        let out = hv.get_content();
        // markers left over (e.g. inside <script>)
        marker_rx()
            .replace_all(&out, |c: &regex::Captures| {
                c[1].parse::<usize>()
                    .ok()
                    .and_then(|i| tags.get(i))
                    .and_then(|t| self.replacement(t))
                    .unwrap_or_default()
            })
            .into_owned()
    }
}

/// A callback registered on a named parser (`ShortcodeParser::get($name)->register($shortcode, $callback)`) at boot:
/// it reads the records of the request's data store (`$parser`, `$store`, `$args`, `$content`, `$shortcode`)
pub type StoreCallback = fn(&ShortcodeParser, &crate::orm::DataStore, &Attrs, &str, &str) -> Option<String>;

/// `ShortcodeParser::$instances`: the callbacks of the named parsers (`regenerator` …)
static NAMED: std::sync::RwLock<Vec<(&'static str, &'static str, StoreCallback)>> = std::sync::RwLock::new(Vec::new());

/// `ShortcodeParser::get($name)->register($shortcode, $callback)`
pub fn register_named(parser: &'static str, shortcode: &'static str, callback: StoreCallback) {
    let mut named = NAMED.write().unwrap();
    named.retain(|(p, s, _)| !(*p == parser && *s == shortcode));
    named.push((parser, shortcode, callback));
}

thread_local! {
    /// the data stores of the requests on this thread, innermost last (PHP: the global database connection)
    static STORES: std::cell::RefCell<Vec<*const crate::orm::DataStore>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Keeps a data store as the current one for the named parsers until it is dropped
pub struct CurrentStore(());

impl CurrentStore {
    /// `store` must outlive the returned guard
    pub fn enter(store: &crate::orm::DataStore) -> CurrentStore {
        STORES.with(|s| s.borrow_mut().push(store as *const _));
        CurrentStore(())
    }
}

impl Drop for CurrentStore {
    fn drop(&mut self) {
        STORES.with(|s| s.borrow_mut().pop());
    }
}

struct NamedHandlers<'s> {
    callbacks: Vec<(&'static str, StoreCallback)>,
    store: Option<&'s crate::orm::DataStore>,
}

impl ShortcodeHandlers for NamedHandlers<'_> {
    fn registered(&self, name: &str) -> bool {
        self.callbacks.iter().any(|(s, _)| *s == name)
    }
    fn call(&self, parser: &ShortcodeParser, name: &str, attrs: &Attrs, content: &str) -> Option<String> {
        let store = self.store?;
        let (_, cb) = self.callbacks.iter().find(|(s, _)| *s == name)?;
        cb(parser, store, attrs, content, name)
    }
}

/// `ShortcodeParser::get($name)->parse($content)` with the current request's data store
pub fn parse_named(name: &str, content: &str) -> String {
    let callbacks: Vec<(&'static str, StoreCallback)> = NAMED.read().unwrap().iter().filter(|(p, _, _)| *p == name).map(|(_, s, c)| (*s, *c)).collect();
    // no shortcodes defined: no parsing
    if callbacks.is_empty() {
        return content.to_string();
    }
    let store = STORES.with(|s| s.borrow().last().copied());
    // SAFETY: an entry is removed when its CurrentStore guard is dropped, which the store outlives
    let store = store.map(|p| unsafe { &*p });
    let handlers = NamedHandlers { callbacks, store };
    ShortcodeParser { handlers: &handlers }.parse(content)
}
