//! SilverStripe\Control\ContentNegotiator – serves a page as HTML or XHTML by the Accept header (when
//! `enabled`, or for a body that starts with an XML declaration), fixing the markup for the format

use std::cell::Cell;

use super::http_response::HTTPResponse;
use crate::core::config::config::Config;
use crate::php_regex::preg_replace;
use ::config::collections::config_collection_interface::Exclude;

/// PHP class name of `ContentNegotiator` (config lookups).
pub const CLASS: &str = "SilverStripe\\Control\\ContentNegotiator";

thread_local! {
    /// `ContentNegotiator::$current_enabled`
    static CURRENT_ENABLED: Cell<Option<bool>> = const { Cell::new(None) };
}

/// What process() reads from the request: `$_GET['forceFormat']`, the User-Agent and Accept headers,
/// and headers_sent()
#[derive(Clone, Debug, Default)]
pub struct NegotiationRequest {
    /// `$_GET['forceFormat']`.
    pub force_format: Option<String>,
    /// The User-Agent header.
    pub user_agent: Option<String>,
    /// The Accept header.
    pub accept: Option<String>,
    /// Whether headers were already sent (PHP `headers_sent()`).
    pub headers_sent: bool,
}

fn config_string(name: &str, default: &str) -> String {
    Config::for_class(CLASS).get(name, Exclude::NONE).map(|v| v.to_php_string()).unwrap_or_else(|| default.to_string())
}

/// `(<tag[^>]*\s+attr)(?!\s*=)` with PCRE backtracking: in each `<tag`, the last `\s+attr` not
/// followed by `\s*=` gets `="attr"`
fn add_boolean_attribute(content: &str, tag: &str, attr: &str) -> String {
    let lower = content.to_ascii_lowercase();
    let open = format!("<{tag}");
    let mut out = String::with_capacity(content.len());
    let mut pos = 0;
    while let Some(start) = lower[pos..].find(&open).map(|i| i + pos) {
        // [^>]* never crosses a `>`
        let tag_end = lower[start..].find('>').map(|i| i + start).unwrap_or(lower.len());
        let mut found = None;
        let mut search_end = tag_end;
        while let Some(i) = lower[start + open.len()..search_end].rfind(attr).map(|i| i + start + open.len()) {
            let preceded_by_space = lower[..i].ends_with(|c: char| c.is_ascii_whitespace());
            let after = &lower[i + attr.len()..];
            let followed_by_eq = after.trim_start_matches(|c: char| c.is_ascii_whitespace()).starts_with('=');
            if preceded_by_space && !followed_by_eq {
                found = Some(i + attr.len());
                break;
            }
            search_end = i;
        }
        match found {
            Some(end) => {
                out.push_str(&content[pos..end]);
                out.push_str(&format!("=\"{attr}\""));
                pos = end;
            }
            None => {
                let next = start + open.len();
                out.push_str(&content[pos..next]);
                pos = next;
            }
        }
    }
    out.push_str(&content[pos..]);
    out
}

#[derive(Default)]
/// `SilverStripe\Control\ContentNegotiator` (static API).
pub struct ContentNegotiator;

impl ContentNegotiator {
    /// enabled_for($response)
    pub fn enabled_for(response: &HTTPResponse) -> bool {
        if let Some(ct) = response.get_header("Content-Type").filter(|c| !c.is_empty()) {
            if !ct.starts_with("text/html") && !ct.starts_with("application/xhtml+xml") {
                return false;
            }
        }
        if Self::get_enabled() {
            return true;
        }
        response.get_body().unwrap_or("").starts_with("<?xml")
    }

    /// getEnabled()
    pub fn get_enabled() -> bool {
        if let Some(e) = CURRENT_ENABLED.with(Cell::get) {
            return e;
        }
        Config::for_class(CLASS).get("enabled", Exclude::NONE).is_some_and(|v| !v.is_empty())
    }

    /// setEnabled($enabled)
    pub fn set_enabled(enabled: Option<bool>) {
        CURRENT_ENABLED.with(|c| c.set(enabled));
    }

    /// process($response)
    pub fn process(response: &mut HTTPResponse, request: &NegotiationRequest) {
        if !Self::enabled_for(response) {
            return;
        }
        let mimes = [("xhtml", "application/xhtml+xml"), ("html", "text/html")];
        let chosen_format = if request.headers_sent {
            config_string("default_format", "html")
        } else if let Some(f) = &request.force_format {
            f.clone()
        } else if request.user_agent.as_deref().is_some_and(|ua| ua.starts_with("W3C_Validator/")) {
            // the W3C validator doesn't send an HTTP_ACCEPT header, but it can support xhtml
            "xhtml".into()
        } else {
            // preference => format, the first format of a preference wins
            let mut q: Vec<(String, &str)> = vec![];
            for (format, mime) in mimes {
                let re = format!("(?i){}(;q=(\\d+\\.\\d+))?", regex::escape(mime));
                if let Some(accept) = &request.accept {
                    if let Some(m) = regex::Regex::new(&re).unwrap().captures(accept) {
                        let preference = m.get(2).map(|p| p.as_str().to_string()).unwrap_or_else(|| "1".into());
                        if !q.iter().any(|(p, _)| *p == preference) {
                            q.push((preference, format));
                        }
                    }
                }
            }
            if q.is_empty() {
                config_string("default_format", "html")
            } else {
                // krsort($q): the highest preference (keys "1" and "0.9" compare as numbers)
                q.sort_by(|a, b| b.0.parse::<f64>().unwrap_or(0.0).partial_cmp(&a.0.parse::<f64>().unwrap_or(0.0)).unwrap());
                q[0].1.to_string()
            }
        };
        let negotiator = ContentNegotiator;
        match chosen_format.as_str() {
            "xhtml" => negotiator.xhtml(response),
            // `$negotiator->$chosenFormat($response)`: any other name is an undefined method
            _ => negotiator.html(response),
        }
    }

    /// xhtml($response)
    pub fn xhtml(&self, response: &mut HTTPResponse) {
        let mut content = response.get_body().unwrap_or("").to_string();
        let encoding = config_string("encoding", "utf-8");
        let content_type = config_string("content_type", "");
        if content_type.is_empty() || content_type == "0" {
            response.add_header("Content-Type", &format!("application/xhtml+xml; charset={encoding}"));
        } else {
            response.add_header("Content-Type", &format!("{content_type}; charset={encoding}"));
        }
        response.add_header("Vary", "Accept");
        // fix base tag
        content = preg_replace(r#"/<base href="([^"]*)"><!--\[if[[^\]*]\] \/><!\[endif\]-->/"#, r#"<base href="$1" />"#, &content);
        content = content.replace("&nbsp;", "&#160;").replace("<br>", "<br />").replace("<hr>", "<hr />");
        content = preg_replace("#(<img[^>]*[^/>])>#i", "\\1/>", &content);
        content = preg_replace("#(<input[^>]*[^/>])>#i", "\\1/>", &content);
        content = preg_replace("#(<param[^>]*[^/>])>#i", "\\1/>", &content);
        content = add_boolean_attribute(&content, "option", "selected");
        content = add_boolean_attribute(&content, "input", "checked");
        response.set_body(Some(&content));
    }

    /// html($response)
    pub fn html(&self, response: &mut HTTPResponse) {
        let encoding = config_string("encoding", "utf-8");
        let content_type = config_string("content_type", "");
        if content_type.is_empty() || content_type == "0" {
            response.add_header("Content-Type", &format!("text/html; charset={encoding}"));
        } else {
            response.add_header("Content-Type", &format!("{content_type}; charset={encoding}"));
        }
        response.add_header("Vary", "Accept");
        let mut content = response.get_body().unwrap_or("").to_string();
        let has_xml_header = content.starts_with("<?xml");
        // fix base tag
        content = preg_replace(r#"/<base href="([^"]*)" \/>/"#, r#"<base href="$1">"#, &content);
        content = preg_replace("#<\\?xml[^>]+\\?>\n?#", "", &content);
        content = content.replace("/>", ">").replace("xml:lang", "lang").replace("application/xhtml+xml", "text/html");
        // only replace the doctype in templates with the xml header
        if has_xml_header {
            content = preg_replace(
                "/<!DOCTYPE[^>]+>/",
                r#"<!DOCTYPE HTML PUBLIC "-//W3C//DTD HTML 4.01//EN" "http://www.w3.org/TR/html4/strict.dtd">"#,
                &content,
            );
        }
        content = preg_replace(r#"/<html xmlns="[^"]+"/"#, "<html ", &content);
        response.set_body(Some(&content));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn negotiates() {
        let mut r = HTTPResponse::create("<?xml version=\"1.0\"?>\n<!DOCTYPE html PUBLIC \"x\"><html xmlns=\"http://www.w3.org/1999/xhtml\" xml:lang=\"en\"><br /></html>");
        ContentNegotiator::process(&mut r, &NegotiationRequest { accept: Some("text/html,application/xhtml+xml;q=0.9".into()), ..Default::default() });
        assert_eq!(
            r.get_body(),
            Some("<!DOCTYPE HTML PUBLIC \"-//W3C//DTD HTML 4.01//EN\" \"http://www.w3.org/TR/html4/strict.dtd\"><html  lang=\"en\"><br ></html>")
        );
        assert_eq!(r.get_header("vary"), Some("Accept"));
        let mut r = HTTPResponse::create("<?xml?><option value=1 selected>a</option><input checked type=x><option selected=\"selected\">");
        ContentNegotiator::process(&mut r, &NegotiationRequest { force_format: Some("xhtml".into()), ..Default::default() });
        assert_eq!(r.get_body(), Some("<?xml?><option value=1 selected=\"selected\">a</option><input checked=\"checked\" type=x/><option selected=\"selected\">"));
        // not enabled for a plain html body
        let mut r = HTTPResponse::create("<p>x</p>");
        ContentNegotiator::process(&mut r, &NegotiationRequest::default());
        assert_eq!(r.get_body(), Some("<p>x</p>"));
    }
}
