//! `SilverStripe\CMS\Model\SiteTreeLinkTracking_Parser` – the links of an HTMLValue: site tree
//! links (`[sitetree_link,id=N]`, with anchors checked against the target page), local anchors and
//! definitely broken links (empty or root-relative after Director::makeRelative()).

use framework::control::{is_site_url, make_relative};
use framework::orm::data_object::{DataObject, OrmError};
use framework::orm::DataStore;
use framework::view::parsers::html_value::HtmlValue;
use framework::view::parsers::shortcode_parser::{Attrs, ShortcodeHandlers, ShortcodeParser};
use html5::dom::{NodeId, DOCUMENT};

/// A link found in the content (`SiteTreeLinkTracking_Parser::process()`).
pub struct Link {
    /// broken | sitetree | localanchor
    pub ty: &'static str,
    /// The ID of the linked page, if any.
    pub target: Option<i64>,
    /// The `<a>` element.
    pub dom_reference: NodeId,
    /// Whether the target page does not exist.
    pub broken: bool,
}

/// the shortcodes registered with the default parser (extractTags only needs their names)
pub(crate) struct Registered;
impl ShortcodeHandlers for Registered {
    fn registered(&self, name: &str) -> bool {
        matches!(name, "embed" | "file_link" | "image" | "sitetree_link")
    }
    fn call(&self, _: &ShortcodeParser, _: &str, _: &Attrs, _: &str) -> Option<String> {
        None
    }
}

/// SiteTree::getAnchorsOnPage()
pub fn anchors_on_page(page: &DataObject) -> Vec<String> {
    let mut content = page.get_str("Content");
    // Shortcodes may contain name/id attributes: replace them with their content first
    for tag in (ShortcodeParser { handlers: &Registered }).extract_tags(&content) {
        content = content.replace(&tag.text, &tag.content);
    }
    // PHP: `\s+(name|id)\s*=\s*(["'])([^\2\s>]*?)\2|…` – the \2 in the class is the byte 0x02
    let re = regex::Regex::new(r#"(?im)\s+(name|id)\s*=\s*(?:"([^\x02\s>]*?)"|'([^\x02\s>]*?)')|\s+(name|id)\s*=\s*([^"']+)[\s +>]"#).unwrap();
    let mut out: Vec<String> = vec![];
    let mut m3 = vec![];
    let mut m5 = vec![];
    for c in re.captures_iter(&content) {
        m3.push(c.get(2).or(c.get(3)).map(|m| m.as_str().to_string()).unwrap_or_default());
        m5.push(c.get(5).map(|m| m.as_str().to_string()).unwrap_or_default());
    }
    for a in m3.into_iter().chain(m5) {
        if !a.is_empty() && a != "0" && !out.contains(&a) {
            out.push(a);
        }
    }
    out
}

/// SiteTreeLinkTracking_Parser::process()
pub fn process(ds: &DataStore, html: &HtmlValue) -> Result<Vec<Link>, OrmError> {
    let mut results = vec![];
    let host = ds.host.clone().unwrap_or_else(|| "localhost".into());
    let page_re = regex::Regex::new(r"(?i)\[sitetree_link(?:\s*|%20|,)?id=(?P<id>[0-9]+)\](#(?P<anchor>.*))?").unwrap();
    let links: Vec<NodeId> = html.dom.descendants(DOCUMENT).into_iter().filter(|&n| html.dom.tag_name(n) == Some("a")).collect();
    for link in links {
        let Some(href) = html.dom.attr(link, "href") else { continue };
        let mut href = href.to_string();
        if is_site_url(&href, &host) {
            href = make_relative(&href);
        }
        // Definitely broken links.
        if href.is_empty() || href.starts_with('/') {
            results.push(Link { ty: "broken", target: None, dom_reference: link, broken: true });
            continue;
        }
        // Link to a page on this site.
        if let Some(c) = page_re.captures(&href) {
            let id: i64 = c["id"].parse().unwrap_or(0);
            let anchor = c.name("anchor").map(|m| m.as_str()).filter(|a| !a.is_empty() && *a != "0");
            let page = DataObject::get_by_id(ds, super::site_tree::CLASS, id)?;
            let broken = match (&page, anchor) {
                (None, _) => true,
                (Some(p), Some(a)) => !anchors_on_page(p).iter().any(|x| x == a),
                _ => false,
            };
            results.push(Link { ty: "sitetree", target: Some(id), dom_reference: link, broken });
            continue;
        }
        // Local anchor.
        if let Some(anchor) = href.strip_prefix('#') {
            let re = regex::Regex::new(&format!(r#"(name|id)="{}""#, regex::escape(anchor))).unwrap();
            let broken = !re.is_match(&html.get_content());
            results.push(Link { ty: "localanchor", target: None, dom_reference: link, broken });
        }
    }
    Ok(results)
}
