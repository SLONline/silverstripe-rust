//! `SilverStripe\Assets\Shortcodes` – FileShortcodeProvider (`[file_link]`) and ImageShortcodeProvider (`[image]`).

pub mod file_link;
pub mod file_link_tracking;
pub mod file_link_tracking_parser;

use std::collections::HashMap;
use std::path::Path;
use std::rc::Rc;

use super::image_manipulation::{FileData, FileEnv};
use super::{File, IMAGE_CLASS};
use framework::orm::DataStore;
use framework::view::parsers::shortcode_parser::{attr, php_numeric, Attrs, ShortcodeParser};
use framework::view::render::Renderer;
use framework::view::value::{raw2xml, Value};

/// `isset($args['id']) && is_numeric($args['id'])` → record id
fn shortcode_id(args: &Attrs) -> Option<i64> {
    attr(args, "id").and_then(php_numeric).map(|f| f as i64)
}

/// FileShortcodeProvider::handle_shortcode()
pub fn file_link(
    parser: &ShortcodeParser,
    args: &Attrs,
    content: &str,
    store: &DataStore,
    base: &Path,
    error_link: &dyn Fn(i64) -> Option<String>,
) -> Option<String> {
    let id = shortcode_id(args)?;
    let mut tag_attrs: Vec<(&str, Option<String>)> = vec![];
    let url = match File::by_id(store, id) {
        Some(f) => {
            // File::getURL($grant = allow_session_grant = false): canView() still grants
            let url = f.url_for(store, false).unwrap_or_default();
            tag_attrs.push(("href", Some(url.clone())));
            tag_attrs.push(("class", Some("file".into())));
            tag_attrs.push(("data-type", Some(f.extension())));
            tag_attrs.push(("data-size", f.size(base)));
            url
        }
        // ErrorPageFileExtension::getErrorRecordFor(404)
        None => {
            let url = error_link(404)?;
            tag_attrs.push(("href", Some(url.clone())));
            url
        }
    };
    if content.is_empty() || content == "0" {
        return Some(url);
    }
    // HTML::createTag('a', $attrs, $parser->parse($content))
    let mut out = String::from("<a");
    for (k, v) in tag_attrs {
        if let Some(v) = v.filter(|v| !v.is_empty()) {
            out.push_str(&format!(" {k}=\"{}\"", raw2xml(&v)));
        }
    }
    out.push('>');
    out.push_str(&parser.parse(content));
    out.push_str("</a>");
    Some(out)
}

/// PHP (int) cast of a string
fn php_int(s: &str) -> i64 {
    let t = s.trim_start_matches([' ', '\t', '\n', '\r', '\x0B', '\x0C']);
    let (neg, digits) = match t.as_bytes().first() {
        Some(b'-') => (true, &t[1..]),
        Some(b'+') => (false, &t[1..]),
        _ => (false, t),
    };
    let n: i64 = digits.bytes().take_while(u8::is_ascii_digit).fold(0i64, |a, d| a.saturating_mul(10).saturating_add((d - b'0') as i64));
    if neg { -n } else { n }
}

/// html_entity_decode() with ENT_QUOTES | ENT_HTML401
fn html_entity_decode(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let parsed = html5::parse(&format!("<body>{}", s.replace('<', "&lt;")));
    let mut out = String::new();
    if let Some(b) = parsed.find_element("body") {
        for n in parsed.descendants(b) {
            if let html5::dom::NodeData::Text(t) = &parsed.nodes[n].data {
                out.push_str(t);
            }
        }
    }
    out
}

const ATTRIBUTE_WHITELIST: &[&str] = &["alt", "class", "height", "loading", "src", "title", "width"];

/// ImageShortcodeProvider::handle_shortcode()
pub fn image(args: &Attrs, env: Rc<dyn FileEnv>, r: &Renderer) -> Option<String> {
    let id = shortcode_id(args)?;
    let record = File::by_id(env.store(), id);
    let found = record.is_some();
    let mut args = args.clone();
    let set = |args: &mut Attrs, k: &str, v: &str| match args.iter_mut().find(|(a, _)| a == k) {
        Some(a) => a.1 = v.to_string(),
        None => args.push((k.to_string(), v.to_string())),
    };

    let record = record.unwrap_or_else(|| File {
        // ImageShortcodeProvider::find_error_record(): an unsaved Image titled "Image not found"
        id: 0,
        class_name: IMAGE_CLASS.into(),
        name: None,
        title: Some(r.engine.translate("SilverStripe\\Assets\\Shortcodes\\ImageShortcodeProvider.IMAGENOTFOUND", "Image not found")),
        filename: None,
        hash: None,
        parent_id: 0,
        can_view_type: None,
        version: 0,
        ..Default::default()
    });
    let mut img = FileData::new(record, env);

    if img.is_image() {
        let width = attr(&args, "width").map(php_int);
        let height = attr(&args, "height").map(php_int);
        let (w, h) = (width.unwrap_or(0), height.unwrap_or(0));
        let (cw, ch) = img.dimensions();
        if w != 0 && h != 0 && (w != cw || h != ch) {
            if let Some(resized) = img.resized_image(w, h) {
                img = resized;
            }
        }
        if w != 0 && h == 0 {
            set(&mut args, "height", "");
        } else if w == 0 && h != 0 {
            set(&mut args, "width", "");
        }
    }

    if let Some(loading) = attr(&args, "loading").filter(|l| !l.is_empty() && *l != "0").map(|l| l.to_lowercase()) {
        args.retain(|(k, _)| k != "loading");
        if img.is_image() {
            img.set_attribute("loading", if loading != "eager" { "lazy" } else { "eager" });
        }
    }

    let mut attrs: Attrs = vec![("src".into(), String::new()), ("alt".into(), String::new())];
    for (k, v) in args.iter().chain([("id".to_string(), String::new()), ("src".to_string(), String::new())].iter()) {
        set(&mut attrs, k, v);
    }
    if !found {
        let t = img.title();
        set(&mut attrs, "alt", &t);
    }
    for (k, v) in &attrs {
        let keep_empty = matches!(k.as_str(), "alt" | "width" | "height");
        if ATTRIBUTE_WHITELIST.contains(&k.as_str())
            && (!v.trim_matches([' ', '\t', '\n', '\r', '\0', '\x0B']).is_empty() || keep_empty)
        {
            img.set_attribute(k, &html_entity_decode(v));
        }
    }

    // renderWith('SilverStripe\Assets\Shortcodes\ImageShortcodeProvider_Image')
    let tpl = r.engine.find_template(&["SilverStripe\\Assets\\Shortcodes\\ImageShortcodeProvider_Image"], None)?;
    Some(r.render_template(&tpl, Value::Obj(Rc::new(img)), HashMap::new()))
}

/// ImageShortcodeProvider::regenerate_shortcode(): the shortcode with `src` set to the record's current URL
/// (registered on the `regenerator` parser, used by ImageShortcodeProvider::regenerate_html_links())
pub fn regenerate_image(_parser: &ShortcodeParser, store: &DataStore, args: &Attrs, _content: &str, shortcode: &str) -> Option<String> {
    let mut args = args.clone();
    // FileShortcodeProvider::find_shortcode_record() (shortcodes_inherit_canview: no canView() check)
    if let Some(record) = shortcode_id(&args).and_then(|id| File::by_id(store, id)) {
        // File::getURL(allow_session_grant = false): null when the file is missing
        let url = record.url_for(store, false).unwrap_or_default();
        match args.iter_mut().find(|(k, _)| k == "src") {
            Some(a) => a.1 = url,
            None => args.push(("src".into(), url)),
        }
    }
    let parts: Vec<String> = args.iter().map(|(k, v)| format!("{k}=\"{}\"", htmlspecialchars_keep_entities(v))).collect();
    Some(format!("[{shortcode} {}]", parts.join(" ")))
}

/// `htmlspecialchars($value, ENT_QUOTES, 'UTF-8', false)`: existing entities are not encoded again
fn htmlspecialchars_keep_entities(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(c) = rest.chars().next() {
        match c {
            '&' => {
                let entity = rest[1..].find(';').map(|e| &rest[1..1 + e]).filter(|name| is_entity(name));
                match entity {
                    Some(name) => {
                        out.push('&');
                        out.push_str(name);
                        out.push(';');
                        rest = &rest[name.len() + 2..];
                        continue;
                    }
                    None => out.push_str("&amp;"),
                }
            }
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#039;"),
            c => out.push(c),
        }
        rest = &rest[c.len_utf8()..];
    }
    out
}

/// a valid entity name for htmlspecialchars() without double encoding: `#123`, `#x1F` or a named entity
fn is_entity(name: &str) -> bool {
    if let Some(num) = name.strip_prefix('#') {
        return match num.strip_prefix(['x', 'X']) {
            Some(hex) => !hex.is_empty() && hex.len() <= 6 && hex.bytes().all(|b| b.is_ascii_hexdigit()),
            None => !num.is_empty() && num.len() <= 7 && num.bytes().all(|b| b.is_ascii_digit()),
        };
    }
    !name.is_empty() && (framework::view::entities401::ENTITIES.iter().any(|(n, _)| *n == name) || name == "apos")
}
