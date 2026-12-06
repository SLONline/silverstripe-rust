//! SilverStripe\Control\HTTP – URL helpers: rewriting the URLs of HTML (absoluteURLs, urlRewriter),
//! a GET variable of a URL (setGetVar), the links and images of HTML, a file's URL and MIME type.
//! The free functions are the rewriting of the template renderer (its RequestContext for the host).

use std::sync::{OnceLock, RwLock};

use regex::{Captures, Regex};

use super::{join_links_with, normalise_trailing_slash_site, RequestContext};
use crate::view::dbfield::{html_entity_decode, raw2xml};

/// HTTP::absoluteURLs()
pub fn absolute_urls(html: &str, req: &RequestContext) -> String {
    static SCHEME: OnceLock<Regex> = OnceLock::new();
    let scheme = SCHEME.get_or_init(|| Regex::new(r"^\w+:").unwrap());
    url_rewriter(html, |url| {
        // no need to rewrite, if uri has a protocol (determined here by existence of reserved URI character ":")
        if scheme.is_match(url) {
            return url.to_string();
        }
        absolute_url(url, req)
    })
}

/// HTTP::urlRewriter()
pub fn url_rewriter(content: &str, code: impl Fn(&str) -> String) -> String {
    static RES: OnceLock<Vec<Regex>> = OnceLock::new();
    let res = RES.get_or_init(|| {
        let mut out = vec![];
        let attribs: [(Option<&str>, &str); 5] =
            [(None, "src"), (None, "background"), (Some("a"), "href"), (Some("link"), "href"), (Some("base"), "href")];
        for (tag, attrib) in attribs {
            let tag_prefix = tag.map(|t| format!("{t} ")).unwrap_or_default();
            out.push(format!(r#"(?i)(<{tag_prefix}[^>]*{attrib} *= *")([^"]*)(")"#));
            out.push(format!(r#"(?i)(<{tag_prefix}[^>]*{attrib} *= *')([^']*)(')"#));
            out.push(format!(r#"(?i)(<{tag_prefix}[^>]*{attrib} *= *)([^"' ]*)( )"#));
        }
        for style in ["background-image", "background", "list-style-image", "list-style", "content"] {
            out.push(format!(r#"(?i)({style}:[^;]*url *\(")([^"]+)("\))"#));
            out.push(format!(r#"(?i)({style}:[^;]*url *\(')([^']+)('\))"#));
            out.push(format!(r#"(?i)({style}:[^;]*url *\()([^"\)')]+)(\))"#));
        }
        out.iter().map(|p| Regex::new(p).unwrap()).collect()
    });
    let mut content = content.to_string();
    for re in res {
        if !re.is_match(&content) {
            continue;
        }
        content = re
            .replace_all(&content, |m: &Captures| {
                // Decode HTML attribute (Convert::xml2raw)
                let url = html_entity_decode(&m[2]);
                format!("{}{}{}", &m[1], raw2xml(&code(&url)), &m[3])
            })
            .into_owned();
    }
    content
}

/// Director::absoluteURL($url) with the default Director::BASE parent
pub fn absolute_url(url: &str, req: &RequestContext) -> String {
    let host = req.host.as_str();
    let normalise = |u: &str| normalise_trailing_slash_site(u, host);
    let protocol = format!("{}://", req.scheme);
    // Check if there is already a protocol given
    if url.starts_with("http://") || url.starts_with("https://") {
        return normalise(url);
    }
    // Absolute urls without protocol are added
    if let Some(rest) = url.strip_prefix("//") {
        return normalise(&format!("{protocol}{rest}"));
    }
    // Root relative urls (Director::protocolAndHost()) and Director::absoluteBaseURL() are the
    // same with base URL `/`
    let parent = format!("{protocol}{host}");
    let url = if url.is_empty() || url == "0" || url == "." || url == "./" { "/" } else { url };
    join_links_with(&[&parent, url], normalise)
}

/// finfo(FILEINFO_MIME_TYPE)->file($path) (the mimevalidator crate registers its libmagic port)
static FINFO: RwLock<Option<fn(&[u8]) -> String>> = RwLock::new(None);

/// pathinfo($filename, PATHINFO_EXTENSION)
fn pathinfo_extension(filename: &str) -> &str {
    let trimmed = filename.trim_end_matches('/');
    let base = trimmed.rsplit('/').next().unwrap_or("");
    match base.rfind('.') {
        Some(i) => &base[i + 1..],
        None => "",
    }
}

/// `(<tag [^>]*` + `attr *= *` at `k` (ASCII case-insensitive): the position after it
fn match_attr_eq(b: &[u8], k: usize, attr: &[u8]) -> Option<usize> {
    let end = k + attr.len();
    if end > b.len() || !b[k..end].eq_ignore_ascii_case(attr) {
        return None;
    }
    let mut i = end;
    while i < b.len() && b[i] == b' ' {
        i += 1;
    }
    if i >= b.len() || b[i] != b'=' {
        return None;
    }
    i += 1;
    while i < b.len() && b[i] == b' ' {
        i += 1;
    }
    Some(i)
}

/// preg_match_all() of `/<{tag} [^>]*{attr} *= *(["'])(.*?)\1[^>]*>/i` (quoted, group 2) or
/// `/<{tag} [^>]*{attr} *= *([^ "'>]+)/i` (unquoted, group 1), with PCRE's backtracking: the
/// greedy `[^>]*` takes the last attribute of the tag that matches
fn match_all_tag_attribute(content: &str, tag: &str, attr: &str, quoted: bool) -> Vec<String> {
    let b = content.as_bytes();
    let open = format!("<{tag} ").into_bytes();
    let attr = attr.as_bytes();
    let mut out = vec![];
    let mut pos = 0;
    while pos + open.len() <= b.len() {
        if !b[pos..pos + open.len()].eq_ignore_ascii_case(&open) {
            pos += 1;
            continue;
        }
        let region_start = pos + open.len();
        // [^>]* never crosses a `>`
        let region_end = b[region_start..].iter().position(|c| *c == b'>').map_or(b.len(), |i| region_start + i);
        let mut found: Option<(usize, usize, usize)> = None;
        for k in (region_start..=region_end).rev() {
            let Some(v) = match_attr_eq(b, k, attr) else { continue };
            if quoted {
                let Some(&q) = b.get(v).filter(|c| **c == b'"' || **c == b'\'') else { continue };
                // (.*?) without newlines up to the quote, then [^>]*> needs a `>` after it
                let mut j = v + 1;
                let mut hit = None;
                while j < b.len() && b[j] != b'\n' {
                    if b[j] == q {
                        if let Some(gt) = b[j + 1..].iter().position(|c| *c == b'>') {
                            hit = Some((v + 1, j, j + 1 + gt + 1));
                            break;
                        }
                    }
                    j += 1;
                }
                if let Some(h) = hit {
                    found = Some(h);
                    break;
                }
            } else {
                let mut j = v;
                while j < b.len() && !matches!(b[j], b' ' | b'"' | b'\'' | b'>') {
                    j += 1;
                }
                if j > v {
                    found = Some((v, j, j));
                    break;
                }
            }
        }
        match found {
            Some((start, end, next)) => {
                out.push(String::from_utf8_lossy(&b[start..end]).into_owned());
                pos = next.max(pos + 1);
            }
            None => pos += 1,
        }
    }
    out
}

/// `SilverStripe\Control\HTTP` (static helpers).
pub struct HTTP;

impl HTTP {
    /// filename2url($filename): the absolute URL of a file under the web root
    pub fn filename2url(filename: &str) -> Option<String> {
        let filename = std::fs::canonicalize(filename).ok()?.to_string_lossy().into_owned();
        // Filter files outside of the webroot
        let base = std::fs::canonicalize(crate::default_base_path()).ok()?.to_string_lossy().into_owned();
        if !filename.starts_with(&base) {
            return None;
        }
        let relative_path = filename[base.len()..].trim_start_matches(['/', '\\']);
        super::director::Director::absolute_url(relative_path, super::director::Director::BASE)
    }

    /// absoluteURLs($html): every URL of the HTML absolute (Director::absoluteURL())
    pub fn absolute_urls(html: &str) -> String {
        static SCHEME: OnceLock<Regex> = OnceLock::new();
        let scheme = SCHEME.get_or_init(|| Regex::new(r"^\w+:").unwrap());
        Self::url_rewriter(html, |url| {
            // no need to rewrite, if uri has a protocol (determined here by existence of reserved URI character ":")
            if scheme.is_match(url) {
                return url.to_string();
            }
            super::director::Director::absolute_url(url, super::director::Director::BASE).unwrap_or_default()
        })
    }

    /// urlRewriter($content, $code)
    pub fn url_rewriter(content: &str, code: impl Fn(&str) -> String) -> String {
        url_rewriter(content, code)
    }

    /// setGetVar($varname, $varvalue, $currentURL = null, $separator = '&')
    pub fn set_get_var(varname: &str, varvalue: &str, current_url: Option<&str>, separator: &str) -> Result<String, String> {
        use super::controller::Controller;
        use super::director::Director;
        let current_url = match current_url {
            Some(u) => u.to_string(),
            None => Director::registered_request().map(|r| r.get_url(true)).unwrap_or_default(),
        };
        let mut uri = current_url;
        let mut is_relative = false;
        // We need absolute URLs for parse_url()
        if Director::is_relative_url(&uri) {
            uri = Controller::join_links(&[&Director::absolute_base_url(), &uri]);
            is_relative = true;
        }
        // try to parse uri
        let parts = crate::php_ops::parse_url(&uri).ok_or_else(|| format!("Can't parse URL: {uri}"))?;
        // Parse params and add new variable
        let mut params = match &parts.query {
            Some(q) => super::request::HttpRequest { query: Some(q.clone()), ..Default::default() }.get_vars_array(),
            None => crate::php_serialize::PhpValue::arr(),
        };
        params.set(varname, crate::php_serialize::PhpValue::str(varvalue));
        // Generate URI segments and formatting
        let scheme = parts.scheme.clone().unwrap_or_else(|| "http".into());
        let mut user = parts.user.clone().filter(|u| !u.is_empty()).unwrap_or_default();
        if !user.is_empty() {
            // format in either user:pass@host.com or user@host.com
            match parts.pass.as_deref().filter(|p| !p.is_empty()) {
                Some(p) => user.push_str(&format!(":{p}@")),
                None => user.push('@'),
            }
        }
        let host = parts.host.clone().unwrap_or_default();
        let port = parts.port.filter(|p| *p != 0).map(|p| format!(":{p}")).unwrap_or_default();
        let path = parts.path.clone().unwrap_or_default();
        // handle URL params which are existing / new
        let query = super::http_build_query(&params);
        let params = if query.is_empty() { String::new() } else { format!("?{}", query.replace('&', separator)) };
        // keep fragments (anchors) intact.
        let fragment = parts.fragment.clone().filter(|f| !f.is_empty()).map(|f| format!("#{f}")).unwrap_or_default();
        // Recompile URI segments
        let new_uri = format!("{scheme}://{user}{host}{port}{path}{params}{fragment}");
        if is_relative {
            return Ok(Controller::join_links(&[&Director::base_url(), &Director::make_relative(&new_uri)]));
        }
        Ok(new_uri)
    }

    /// RAW_setGetVar($varname, $varvalue, $currentURL = null)
    pub fn raw_set_get_var(varname: &str, varvalue: &str, current_url: Option<&str>) -> Result<String, String> {
        Self::set_get_var(varname, varvalue, current_url, "&").map(|url| crate::core::convert::xml2raw(&url))
    }

    /// findByTagAndAttribute($content, $attributes): None where PHP returns null
    pub fn find_by_tag_and_attribute(content: &str, attributes: &[(&str, &str)]) -> Option<Vec<String>> {
        let mut result = vec![];
        for (tag, attribute) in attributes {
            result.extend(match_all_tag_attribute(content, tag, attribute, true));
            result.extend(match_all_tag_attribute(content, tag, attribute, false));
        }
        (!result.is_empty()).then_some(result)
    }

    /// getLinksIn($content)
    pub fn get_links_in(content: &str) -> Option<Vec<String>> {
        Self::find_by_tag_and_attribute(content, &[("a", "href")])
    }

    /// getImagesIn($content)
    pub fn get_images_in(content: &str) -> Option<Vec<String>> {
        Self::find_by_tag_and_attribute(content, &[("img", "src")])
    }

    /// the finfo of the server (`class_exists('finfo')`)
    pub fn set_finfo(finfo: fn(&[u8]) -> String) {
        *FINFO.write().unwrap() = Some(finfo);
    }

    /// get_mime_type($filename): finfo of the file under BASE_PATH, else the `MimeTypes` config by
    /// extension
    pub fn get_mime_type(filename: &str) -> String {
        let path = format!("{}/{filename}", crate::default_base_path().display());
        if let Some(finfo) = *FINFO.read().unwrap() {
            if std::path::Path::new(&path).exists() {
                if let Ok(data) = std::fs::read(&path) {
                    return finfo(&data);
                }
            }
        }
        // Fallback to use the list from the HTTP.yml configuration and rely on the file extension
        let ext = pathinfo_extension(filename).to_lowercase();
        super::http_mime_types::MIME_TYPES
            .iter()
            .find(|(e, _)| *e == ext)
            .map(|(_, m)| m.to_string())
            .unwrap_or_else(|| "application/unknown".into())
    }
}

#[cfg(test)]
mod http_struct_tests {
    use super::HTTP;

    fn l(v: &[&str]) -> Option<Vec<String>> {
        Some(v.iter().map(|s| s.to_string()).collect())
    }

    #[test]
    fn finds_links_and_images_like_php() {
        // PHP 8.5 HTTP::getLinksIn() / getImagesIn()
        let c = r#"<a href="x.html">a</a> <A HREF = 'y' title="t">b</A> <a title="z" href=plain>c</a>"#;
        assert_eq!(HTTP::get_links_in(c), l(&["x.html", "y", "plain"]));
        assert_eq!(HTTP::get_images_in(c), None);
        assert_eq!(HTTP::get_links_in(r#"<a href="a" data-href="b">x</a>"#), l(&["b"]));
        assert_eq!(HTTP::get_links_in(r#"<a href="a>b" x>q</a>"#), l(&["a>b"]));
        assert_eq!(HTTP::get_links_in("<a href=\"a\nb\">q</a> <a href='z'"), None);
        assert_eq!(HTTP::get_images_in(r#"<img src="i.png" alt="x"><img alt=1 src=j.gif />"#), l(&["i.png", "j.gif"]));
        assert_eq!(HTTP::get_links_in(r#"<a  href="no">x</a><a href="">e</a>"#), l(&["no", ""]));
    }

    #[test]
    fn sets_get_vars_like_php() {
        let cases = [
            ("http://u:p@h.com:81/p/a?x=1&y[]=2#f", [
                "http://u:p@h.com:81/p/a?x=1&y%5B0%5D=2&n=v%261#f",
                "http://u:p@h.com:81/p/a?x=2&amp;y%5B0%5D=2#f",
                "http://u:p@h.com:81/p/a?x=1&y%5B0%5D=2&a=1#f",
            ]),
            ("https://h.com/", ["https://h.com/?n=v%261", "https://h.com/?x=2", "https://h.com/?a=1"]),
            ("http://h.com/p?a=b&c=d", ["http://h.com/p?a=b&c=d&n=v%261", "http://h.com/p?a=b&amp;c=d&amp;x=2", "http://h.com/p?a=1&c=d"]),
            ("//h.com/x?q=1", ["http://h.com/x?q=1&n=v%261", "http://h.com/x?q=1&amp;x=2", "http://h.com/x?q=1&a=1"]),
        ];
        for (u, [a, b, c]) in cases {
            assert_eq!(HTTP::set_get_var("n", "v&1", Some(u), "&").unwrap(), a);
            assert_eq!(HTTP::set_get_var("x", "2", Some(u), "&amp;").unwrap(), b);
            assert_eq!(HTTP::raw_set_get_var("a", "1", Some(u)).unwrap(), c);
        }
    }

    #[test]
    fn mime_types_by_extension_like_php() {
        for (f, m) in [
            ("a.PDF", "application/pdf"),
            ("x/y.jpg", "image/jpeg"),
            ("noext", "application/unknown"),
            ("a.tar.gz", "application/gzip"),
            ("dir.d/file", "application/unknown"),
            ("favicon.ico", "image/x-icon"),
        ] {
            assert_eq!(HTTP::get_mime_type(f), m, "{f}");
        }
    }
}
