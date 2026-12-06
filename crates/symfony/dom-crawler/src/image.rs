//! `Symfony\Component\DomCrawler\Image` – the URI of an `<img>` element (its src)

use html5::dom::{Dom, NodeId};

use super::abstract_uri_element::{self, check_base};

/// `Symfony\Component\DomCrawler\Image`: an `<img>` element and the URI of its page.
pub struct Image<'a> {
    dom: &'a Dom,
    node: NodeId,
    current_uri: Option<String>,
}

impl<'a> Image<'a> {
    /// new Image($node, $currentUri): the method is GET
    pub fn new(dom: &'a Dom, node: NodeId, current_uri: Option<&str>) -> Result<Image<'a>, String> {
        let node = Self::set_node(dom, node)?;
        let image = Image { dom, node, current_uri: current_uri.map(str::to_string) };
        check_base(&image.get_raw_uri(), image.current_uri.as_deref())?;
        Ok(image)
    }

    /// getNode()
    pub fn get_node(&self) -> NodeId {
        self.node
    }

    /// getMethod()
    pub fn get_method(&self) -> String {
        "GET".into()
    }

    /// getUri()
    pub fn get_uri(&self) -> Result<String, String> {
        abstract_uri_element::get_uri(&self.get_raw_uri(), self.current_uri.as_deref())
    }

    /// getRawUri(): the src attribute
    fn get_raw_uri(&self) -> String {
        self.dom.attr(self.node, "src").unwrap_or("").to_string()
    }

    /// setNode(): only img (LogicException otherwise)
    fn set_node(dom: &Dom, node: NodeId) -> Result<NodeId, String> {
        let name = dom.tag_name(node).unwrap_or("");
        if name != "img" {
            return Err(format!("Unable to visualize a \"{name}\" tag."));
        }
        Ok(node)
    }
}
