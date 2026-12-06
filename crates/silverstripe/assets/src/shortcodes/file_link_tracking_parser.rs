//! `SilverStripe\Assets\Shortcodes\FileLinkTrackingParser` – the file links of an HTMLValue:
//! `<a href="[file_link,id=N]">` (with the element, so the tracker can mark it broken) and
//! `[image id=N]` shortcodes in the content.

use framework::orm::DataStore;
use framework::php_serialize::PhpValue;
use framework::view::parsers::html_value::HtmlValue;
use html5::dom::{NodeId, DOCUMENT};

/// A file link found in the content.
pub struct Link {
    /// file | image
    pub ty: &'static str,
    /// The ID of the linked File.
    pub target: i64,
    /// The `<a>` element of the link (none for `[image]` shortcodes).
    pub dom_reference: Option<NodeId>,
    /// Whether the file does not exist.
    pub broken: bool,
}

fn count(ds: &DataStore, sql: &str, id: i64) -> Result<i64, String> {
    let rows = ds.prepared(sql, &[PhpValue::Int(id)])?;
    Ok(rows.first().and_then(|r| r.first()).map(|(_, v)| v.to_int()).unwrap_or(0))
}

/// FileLinkTrackingParser::process()
pub fn process(ds: &DataStore, html: &HtmlValue) -> Result<Vec<Link>, String> {
    let mut results = vec![];
    let file_re = regex::Regex::new(r#"(?i)\[file_link([^\]]+)\bid=(["])?(?P<id>\d+)\D"#).unwrap();
    let links: Vec<NodeId> = html.dom.descendants(DOCUMENT).into_iter().filter(|&n| html.dom.tag_name(n) == Some("a")).collect();
    for link in links {
        // Ensure href exists
        let Some(href) = html.dom.attr(link, "href") else { continue };
        if href.is_empty() || href == "0" {
            continue;
        }
        // Link to a file on this site.
        if let Some(c) = file_re.captures(href) {
            let id: i64 = c["id"].parse().unwrap_or(0);
            // File::get()->filter('ID', $id)->count() (draft: Live is skipped by the tracker)
            let broken = count(ds, "SELECT COUNT(*) FROM \"File\" WHERE \"ID\" = ?", id)? == 0;
            results.push(Link { ty: "file", target: id, dom_reference: Some(link), broken });
        }
    }
    // Find all [image ] shortcodes (will be inline, not inside attributes)
    let image_re = regex::Regex::new(r#"(?i)\[image([^\]]+)\bid=(["])?(?P<id>\d+)\D"#).unwrap();
    let content = html.get_content();
    for c in image_re.captures_iter(&content) {
        let id: i64 = c["id"].parse().unwrap_or(0);
        let broken = count(
            ds,
            "SELECT COUNT(*) FROM \"File\" WHERE \"ID\" = ? AND \"ClassName\" IN ('SilverStripe\\\\Assets\\\\Image')",
            id,
        )? == 0;
        results.push(Link { ty: "image", target: id, dom_reference: None, broken });
    }
    Ok(results)
}

/// toggleElementClass(): add or remove a class of an element
pub fn toggle_element_class(html: &mut HtmlValue, el: NodeId, class: &str, toggle: bool) {
    let current = html.dom.attr(el, "class").unwrap_or("").trim().to_string();
    let mut classes: Vec<String> = current.split(' ').filter(|c| !c.is_empty() && *c != "0").map(|c| c.to_string()).collect();
    if toggle {
        // array_unique(array_merge($classes, [$class]))
        classes.push(class.to_string());
        let mut seen: Vec<String> = vec![];
        classes.retain(|c| if seen.contains(c) { false } else { seen.push(c.clone()); true });
    } else {
        classes.retain(|c| c != class);
    }
    if !classes.is_empty() {
        html.dom.set_attr(el, "class", &classes.join(" "));
    } else if let html5::dom::NodeData::Element { attrs, .. } = &mut html.dom.nodes[el].data {
        attrs.retain(|(k, _)| k != "class");
    }
}
