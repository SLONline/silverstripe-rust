//! `SilverStripe\View\Shortcodes\EmbedShortcodeProvider`: the `[embed]` shortcode (registered on the default
//! ShortcodeParser by framework's `_config.php`).
//!
//! The cache is `Psr\SimpleCache\CacheInterface.EmbedShortcodeProvider` ([`cache`]: the CacheFactory's
//! filesystem cache); the caller wraps it in the VersionedCacheAdapter of the reading mode (versioned's
//! ProxyCacheFactory), which the framework cannot see.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::OnceLock;

use regex::Regex;

use crate::core::cache::factories::{cache_args, CacheFactory, DefaultCacheFactory};
use crate::core::cache::CacheInterface;
use crate::core::config::config::Config;
use crate::core::convert::raw2att;
use crate::model::array_data::ArrayData;
use crate::php_serialize::PhpValue;
use crate::view::embed::embed_container::EmbedContainer;
use crate::view::embed::embeddable::Embeddable;
use crate::view::html::HTML;
use crate::view::parsers::shortcode_parser::{Attrs, ShortcodeParser};
use crate::view::render::Renderer;
use crate::view::value::Value;

/// The PHP class name `SilverStripe\View\Shortcodes\EmbedShortcodeProvider`.
pub const CLASS: &str = "SilverStripe\\View\\Shortcodes\\EmbedShortcodeProvider";

thread_local! {
    /// `EmbedShortcodeProvider::$extractorUrl`
    static EXTRACTOR_URL: RefCell<String> = const { RefCell::new(String::new()) };
}

/// get_shortcodes()
pub fn get_shortcodes() -> &'static [&'static str] {
    &["embed"]
}

/// getCache(): `Psr\SimpleCache\CacheInterface.EmbedShortcodeProvider` (framework `_config/cache.yml`)
pub fn cache(base_path: &str) -> Result<Box<dyn CacheInterface>, String> {
    DefaultCacheFactory::new(base_path).create("Psr\\SimpleCache\\CacheInterface.EmbedShortcodeProvider", &cache_args("EmbedShortcodeProvider", 86400))
}

fn arg<'a>(arguments: &'a Attrs, key: &str) -> Option<&'a str> {
    arguments.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
}

/// PHP `empty()` of a string
fn empty(s: Option<&str>) -> bool {
    matches!(s, None | Some("") | Some("0"))
}

/// handle_shortcode($arguments, $content, $parser, $shortcode): the media of the URL as HTML
pub fn handle_shortcode(arguments: &Attrs, content: &str, r: &Renderer, cache: Option<&dyn CacheInterface>) -> String {
    // Get service URL
    let service_url = if !empty(Some(content)) {
        content.to_string()
    } else if !empty(arg(arguments, "url")) {
        arg(arguments, "url").unwrap_or_default().to_string()
    } else {
        return String::new();
    };
    let class = arg(arguments, "class").unwrap_or("");
    let width = arg(arguments, "width").unwrap_or("");
    let height = arg(arguments, "height").unwrap_or("");

    // Try to use cached result
    let key = derive_cache_key(&service_url, class, width, height);
    if let Some(cache) = cache {
        if cache.has(&key) {
            return cache.get(&key, PhpValue::Null).to_php_string();
        }
    }

    // See https://github.com/oscarotero/Embed#example-with-all-options for service arguments
    let mut service_arguments: Vec<(String, PhpValue)> = vec![];
    if !empty(arg(arguments, "width")) {
        service_arguments.push(("min_image_width".into(), PhpValue::str(width)));
    }
    if !empty(arg(arguments, "height")) {
        service_arguments.push(("min_image_height".into(), PhpValue::str(height)));
    }
    let mut embeddable = EmbedContainer::new(&service_url);
    // Process embed
    if !service_arguments.is_empty() {
        // array_merge($serviceArguments, (array) $embeddable->getOptions())
        let mut options = service_arguments;
        for (k, v) in embeddable.get_options().to_vec() {
            match options.iter_mut().find(|(o, _)| *o == k) {
                Some(o) => o.1 = v,
                None => options.push((k, v)),
            }
        }
        embeddable.set_options(options);
    }
    // Process embeddable
    if let Err(e) = embeddable.get_extractor() {
        let message = if crate::control::director::Director::is_dev() {
            e.message
        } else {
            r.engine.translate(&format!("{CLASS}.INVALID_URL"), "There was a problem loading the media.")
        };
        return HTML::create_tag(
            "div",
            &[("class", PhpValue::str("ss-media-exception embed"))],
            Some(&HTML::create_tag("p", &[], Some(&message))),
        );
    }
    let html = embeddable_to_html(&embeddable, arguments, r);
    // Fallback to link to service (the link is not returned)
    if html.is_empty() {
        let _ = link_embed(arguments, &service_url, &service_url, r);
    }
    // Cache result
    if !html.is_empty() {
        if let Some(cache) = cache {
            cache.set(&key, PhpValue::Str(html.clone()), None);
        }
    }
    html
}

/// embeddableToHtml(Embeddable $embeddable, array $arguments)
pub fn embeddable_to_html(embeddable: &EmbedContainer, arguments: &Attrs, r: &Renderer) -> String {
    let Ok(extractor) = embeddable.get_extractor() else { return String::new() };
    EXTRACTOR_URL.with(|u| *u.borrow_mut() = extractor.url.clone());
    let embed_type = embeddable.get_type().unwrap_or("link");
    let mut arguments = arguments.clone();
    // Process types
    match embed_type {
        "video" | "rich" => {
            // Attempt to inherit width (but leave height auto)
            if empty(arg(&arguments, "width")) {
                if let Ok(w) = embeddable.get_width() {
                    set(&mut arguments, "width", &w.to_string());
                }
            }
            let html = extractor.code.as_ref().map(|c| c.html.clone()).unwrap_or_default();
            video_embed(arguments, &html, r)
        }
        "photo" => photo_embed(&arguments, &extractor.url, r),
        "link" => link_embed(&arguments, &extractor.url, extractor.title.as_deref().unwrap_or(""), r),
        _ => String::new(),
    }
}

fn set(arguments: &mut Attrs, key: &str, value: &str) {
    match arguments.iter_mut().find(|(k, _)| k == key) {
        Some(a) => a.1 = value.to_string(),
        None => arguments.push((key.to_string(), value.to_string())),
    }
}

/// `intval()` of a string argument
fn intval(s: &str) -> i64 {
    PhpValue::str(s).to_int()
}

/// The template of an embed (`renderWith(EmbedShortcodeProvider::class . '_' . $kind)`)
fn render(kind: &str, data: Vec<(&str, Value)>, r: &Renderer) -> String {
    let Some(tpl) = r.engine.find_template(&[&format!("{CLASS}_{kind}")], None) else { return String::new() };
    r.render_template(&tpl, ArrayData::new(data).value(), HashMap::new())
}

/// the arguments as a template value (an associative array is an ArrayData of strings)
fn arguments_value(arguments: &Attrs) -> Value {
    ArrayData::from_pairs(arguments.iter().map(|(k, v)| (k.clone(), Value::text(v.as_str()))).collect()).value()
}

/// videoEmbed($arguments, $content)
fn video_embed(mut arguments: Attrs, content: &str, r: &Renderer) -> String {
    // Ensure outer div has given width (but leave height auto)
    if !empty(arg(&arguments, "width")) {
        let style = format!("width: {}px;", intval(arg(&arguments, "width").unwrap_or("")));
        set(&mut arguments, "style", &style);
    }
    if !empty(arg(&arguments, "caption")) {
        let caption = htmlentities_quotes_keep_entities(arg(&arguments, "caption").unwrap_or(""));
        set(&mut arguments, "caption", &caption);
    }
    // override iframe dimension attributes provided by webservice with ones specified in shortcode arguments
    let mut content = content.to_string();
    for attr in ["width", "height"] {
        let Some(value) = arg(&arguments, attr).filter(|v| !empty(Some(v))) else { continue };
        for quote in ['"', '\''] {
            let rx = Regex::new(&format!(r"(<iframe .*?){attr}={quote}([0-9]+){quote}([^>]+>)")).unwrap();
            content = rx.replace_all(&content, |c: &regex::Captures| format!("{}{attr}={quote}{value}{quote}{}", &c[1], &c[3])).into_owned();
        }
    }
    let mut attributes = build_attribute_list_from_arguments(&arguments, &["width", "height", "url", "caption"]);
    if let Some(style) = arg(&arguments, "style") {
        attributes.push(attribute("style", &raw2att(style)));
    }
    let content = sandbox_html(&content, &arguments);
    render(
        "video",
        vec![("Arguments", arguments_value(&arguments)), ("Attributes", Value::List(attributes.into())), ("Content", Value::html(content))],
        r,
    )
}

/// linkEmbed($arguments, $href, $title)
fn link_embed(arguments: &Attrs, href: &str, title: &str, r: &Renderer) -> String {
    let title = if !empty(arg(arguments, "caption")) { arg(arguments, "caption").unwrap_or("") } else { title };
    render(
        "link",
        vec![
            ("Arguments", arguments_value(arguments)),
            ("Attributes", Value::List(build_attribute_list_from_arguments(arguments, &["width", "height", "url", "caption"]).into())),
            ("Href", Value::text(href)),
            ("Title", Value::text(title)),
        ],
        r,
    )
}

/// photoEmbed($arguments, $src)
fn photo_embed(arguments: &Attrs, src: &str, r: &Renderer) -> String {
    render(
        "photo",
        vec![
            ("Arguments", arguments_value(arguments)),
            ("Attributes", Value::List(build_attribute_list_from_arguments(arguments, &["url"]).into())),
            ("Src", Value::text(src)),
        ],
        r,
    )
}

fn attribute(name: &str, value: &str) -> Value {
    ArrayData::new(vec![("Name", Value::text(name)), ("Value", Value::text(value))]).value()
}

/// buildAttributeListFromArguments(): the whitelisted, non-empty arguments as Name / Value (raw2att())
fn build_attribute_list_from_arguments(arguments: &Attrs, exclude: &[&str]) -> Vec<Value> {
    const WHITELIST: &[&str] = &["url", "thumbnail", "class", "width", "height", "caption"];
    arguments
        .iter()
        .filter(|(k, v)| WHITELIST.contains(&k.as_str()) && !v.trim_matches([' ', '\t', '\n', '\r', '\0', '\x0B']).is_empty())
        .filter(|(k, _)| !exclude.contains(&k.as_str()))
        .map(|(k, v)| attribute(k, &raw2att(v)))
        .collect()
}

/// flushCachedShortcodes(ShortcodeParser $parser, string $content): deletes the cached `[embed]` shortcodes
/// of the content
pub fn flush_cached_shortcodes(parser: &ShortcodeParser, content: &str, cache: &dyn CacheInterface) {
    for tag in parser.extract_tags(content) {
        if tag.open != "embed" {
            continue;
        }
        let attr = |k: &str| tag.attrs.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone()).unwrap_or_default();
        // $tag['content'] ?? $tag['attrs']['url']: extractTags() always sets the content ('' when the tag
        // is not closed), so the url attribute is never read
        let url = tag.content.clone();
        if url.is_empty() || url == "0" {
            continue;
        }
        let key = derive_cache_key(&url, &attr("class"), &attr("width"), &attr("height"));
        if cache.has(&key) {
            cache.delete(&key);
        }
    }
}

/// deriveCacheKey()
fn derive_cache_key(url: &str, class: &str, width: &str, height: &str) -> String {
    ["embed-shortcode".to_string(), clean_key_segment(url), clean_key_segment(class), clean_key_segment(width), clean_key_segment(height)]
        .into_iter()
        .filter(|s| !s.is_empty() && s != "0")
        .collect::<Vec<_>>()
        .join("-")
}

/// cleanKeySegment(): only alphanumeric and dash
fn clean_key_segment(s: &str) -> String {
    s.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').collect()
}

/// `htmlentities($s, ENT_QUOTES, 'UTF-8', false)`: existing entities are not encoded again
fn htmlentities_quotes_keep_entities(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(c) = rest.chars().next() {
        if c == '&' {
            if let Some(end) = rest[1..].find(';') {
                let name = &rest[1..1 + end];
                if is_entity(name) {
                    out.push_str(&rest[..end + 2]);
                    rest = &rest[end + 2..];
                    continue;
                }
            }
            out.push_str("&amp;");
        } else if c == '\'' {
            out.push_str("&#039;");
        } else {
            out.push_str(&crate::core::convert::htmlentities_compat(c.encode_utf8(&mut [0; 4])));
        }
        rest = &rest[c.len_utf8()..];
    }
    out
}

/// a named (HTML 4.01) or numeric character reference
fn is_entity(name: &str) -> bool {
    if let Some(num) = name.strip_prefix('#') {
        return match num.strip_prefix(['x', 'X']) {
            Some(hex) => !hex.is_empty() && hex.chars().all(|c| c.is_ascii_hexdigit()),
            None => !num.is_empty() && num.chars().all(|c| c.is_ascii_digit()),
        };
    }
    !name.is_empty() && crate::view::entities401::ENTITIES.iter().any(|(n, _)| *n == name)
}

/// sandboxHtml(): third-party HTML in an iframe whose src is a data URL (a lone `<iframe>` keeps its safe
/// attributes)
fn sandbox_html(html: &str, arguments: &Attrs) -> String {
    // Do not sandbox if the domain is excluded
    if domain_is_excluded_from_sandboxing() {
        return html.to_string();
    }
    static OPEN: OnceLock<Regex> = OnceLock::new();
    static CLOSE: OnceLock<Regex> = OnceLock::new();
    let open = OPEN.get_or_init(|| Regex::new(r"^<iframe[^>]*>").unwrap());
    // PCRE `$`: the end, or before a final newline
    let close = CLOSE.get_or_init(|| Regex::new(r"</iframe[ \t\n\x0B\x0C\r]*>\n?\z").unwrap());
    // Do not sandbox if the html is a single iframe
    if open.is_match(html) && close.is_match(html) && html.matches('<').count() <= 2 {
        return remove_dangerous_attributes(html);
    }
    // Sandbox the html in an iframe
    let mut style = String::new();
    if !empty(arg(arguments, "width")) {
        style.push_str(&format!("width:{}px;", intval(arg(arguments, "width").unwrap_or(""))));
    }
    if !empty(arg(arguments, "height")) {
        style.push_str(&format!("height:{}px;", intval(arg(arguments, "height").unwrap_or(""))));
    }
    let mut attrs: Vec<(String, PhpValue)> = vec![("frameborder".into(), PhpValue::str("0"))];
    for (k, v) in Config::for_class(CLASS).get_string_map("sandboxed_iframe_attributes") {
        match attrs.iter_mut().find(|(a, _)| *a == k) {
            Some(a) => a.1 = PhpValue::Str(v),
            None => attrs.push((k, PhpValue::Str(v))),
        }
    }
    let src = format!("data:text/html;charset=utf-8,{}", crate::control::rawurlencode(html));
    match attrs.iter_mut().find(|(a, _)| a == "src") {
        Some(a) => a.1 = PhpValue::Str(src),
        None => attrs.push(("src".into(), PhpValue::Str(src))),
    }
    match attrs.iter_mut().find(|(a, _)| a == "style") {
        Some(a) => {
            let s = format!("{};{style}", a.1.to_php_string());
            a.1 = PhpValue::Str(s.trim_start_matches(';').to_string());
        }
        None => attrs.push(("style".into(), PhpValue::Str(style))),
    }
    let attrs: Vec<(&str, PhpValue)> = attrs.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
    HTML::create_tag("iframe", &attrs, None)
}

/// removeDangerousAttributes(): the opening `<iframe>` tag keeps only the allowed attributes, and no src of a
/// dangerous scheme
fn remove_dangerous_attributes(html: &str) -> String {
    const ALLOWED: &[&str] = &[
        "src", "width", "height", "frameborder", "allow", "allowfullscreen", "webkitallowfullscreen", "mozallowfullscreen",
        "referrerpolicy", "loading", "scrolling", "allowtransparency", "title",
    ];
    const DANGEROUS_SCHEMES: &[&str] = &["javascript", "data", "vbscript", "file"];
    static TAG: OnceLock<Regex> = OnceLock::new();
    static ATTR: OnceLock<Regex> = OnceLock::new();
    static CTRL: OnceLock<Regex> = OnceLock::new();
    let tag = TAG.get_or_init(|| Regex::new(r#"(?i)^<iframe(?:"[^"]*"|'[^']*'|[^>])*>"#).unwrap());
    // PCRE (non-UTF) \s
    let attr = ATTR.get_or_init(|| {
        Regex::new(r#"[ \t\n\x0B\x0C\r/]+([a-zA-Z_:][a-zA-Z0-9_:.\-]*)([ \t\n\x0B\x0C\r]*=[ \t\n\x0B\x0C\r]*("[^"]*"|'[^']*'|[^ \t\n\x0B\x0C\r>]*))?"#).unwrap()
    });
    let ctrl = CTRL.get_or_init(|| Regex::new(r"[\x00-\x20]+").unwrap());
    tag.replace(html, |m: &regex::Captures| {
        attr.replace_all(&m[0], |a: &regex::Captures| {
            let name = a[1].to_lowercase();
            if !ALLOWED.contains(&name.as_str()) {
                return String::new();
            }
            if name == "src" {
                if let Some(v) = a.get(3) {
                    let value = crate::view::dbfield::html_entity_decode(v.as_str().trim_matches(['"', '\'']));
                    let value = ctrl.replace_all(&value, "");
                    let scheme = crate::php_ops::parse_url(&value).and_then(|u| u.scheme).unwrap_or_default().to_lowercase();
                    if DANGEROUS_SCHEMES.contains(&scheme.as_str()) {
                        return String::new();
                    }
                }
            }
            a[0].to_string()
        })
        .into_owned()
    })
    .into_owned()
}

/// domainIsExcludedFromSandboxing(): the host of the extractor's URL ends with an excluded domain
fn domain_is_excluded_from_sandboxing() -> bool {
    let url = EXTRACTOR_URL.with(|u| u.borrow().clone());
    let domain = crate::php_ops::parse_url(&url).and_then(|u| u.host).unwrap_or_default();
    for excluded in Config::for_class(CLASS).get_strings("domains_excluded_from_sandboxing") {
        let excluded_domain = crate::php_ops::parse_url(&excluded)
            .and_then(|u| u.host)
            .filter(|h| !h.is_empty())
            .or_else(|| crate::php_ops::parse_url(&format!("http://{excluded}")).and_then(|u| u.host).filter(|h| !h.is_empty()));
        // RuntimeException('Not a valid domain: ...'): not excluded
        let Some(excluded_domain) = excluded_domain else { continue };
        if domain.ends_with(&excluded_domain) {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cache_keys_and_entities() {
        assert_eq!(derive_cache_key("https://www.youtube.com/watch?v=abc", "", "640", ""), "embed-shortcode-httpswwwyoutubecomwatchvabc-640");
        assert_eq!(htmlentities_quotes_keep_entities("A & B &amp; 'C' <é>"), "A &amp; B &amp; &#039;C&#039; &lt;&eacute;&gt;");
        assert_eq!(
            remove_dangerous_attributes(r#"<iframe src="javascript:alert(1)" onload="x()" width="640"></iframe>"#),
            r#"<iframe width="640"></iframe>"#
        );
        assert_eq!(
            remove_dangerous_attributes(r#"<iframe src="https://e.com/v" allowfullscreen style="a"></iframe>"#),
            r#"<iframe src="https://e.com/v" allowfullscreen></iframe>"#
        );
    }
}
