//! `Symfony\Component\DomCrawler\Link` – the URI of an `<a>`, `<area>` or `<link>` element (its href)

use html5::dom::{Dom, NodeId};

use super::abstract_uri_element::{self, check_base};

/// `Symfony\Component\DomCrawler\Link`: an `<a>`, `<area>` or `<link>` element and the URI of its page.
pub struct Link<'a> {
    dom: &'a Dom,
    node: NodeId,
    current_uri: Option<String>,
    method: Option<String>,
}

impl<'a> Link<'a> {
    /// new Link($node, $currentUri, $method = 'GET')
    pub fn new(dom: &'a Dom, node: NodeId, current_uri: Option<&str>, method: Option<&str>) -> Result<Link<'a>, String> {
        let node = Self::set_node(dom, node)?;
        let link = Link { dom, node, current_uri: current_uri.map(str::to_string), method: abstract_uri_element::method(method) };
        check_base(&link.get_raw_uri(), link.current_uri.as_deref())?;
        Ok(link)
    }

    /// getNode()
    pub fn get_node(&self) -> NodeId {
        self.node
    }

    /// getMethod()
    pub fn get_method(&self) -> String {
        self.method.clone().unwrap_or_else(|| "GET".into())
    }

    /// getUri()
    pub fn get_uri(&self) -> Result<String, String> {
        abstract_uri_element::get_uri(&self.get_raw_uri(), self.current_uri.as_deref())
    }

    /// getRawUri(): the href attribute
    fn get_raw_uri(&self) -> String {
        self.dom.attr(self.node, "href").unwrap_or("").to_string()
    }

    /// setNode(): only a, area and link (LogicException otherwise)
    fn set_node(dom: &Dom, node: NodeId) -> Result<NodeId, String> {
        let name = dom.tag_name(node).unwrap_or("");
        if name != "a" && name != "area" && name != "link" {
            return Err(format!("Unable to navigate from a \"{name}\" tag."));
        }
        Ok(node)
    }
}
