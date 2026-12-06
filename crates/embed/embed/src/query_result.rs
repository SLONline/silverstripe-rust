//! `Embed\QueryResult` – the nodes of a Document selection and typed reads of the first one

use html5::dom::NodeId;

use crate::document::Document;
use crate::functions::clean;

/// `Embed\QueryResult`.
pub struct QueryResult<'a> {
    document: &'a Document,
    nodes: Vec<NodeId>,
}

impl<'a> QueryResult<'a> {
    /// A result of `nodes` of `document`.
    pub fn new(document: &'a Document, nodes: Vec<NodeId>) -> QueryResult<'a> {
        QueryResult { document, nodes }
    }

    /// node(): the first element
    pub fn node(&self) -> Option<NodeId> {
        self.nodes.first().copied().filter(|&n| self.document.dom().is_element(n))
    }

    /// The selected nodes.
    pub fn nodes(&self) -> &[NodeId] {
        &self.nodes
    }

    /// filter($callback)
    pub fn filter(mut self, callback: impl Fn(NodeId) -> bool) -> Self {
        self.nodes.retain(|&n| callback(n));
        self
    }

    /// get($attribute): the attribute of the first node, or its text
    pub fn get(&self, attribute: Option<&str>) -> Option<String> {
        let node = self.node()?;
        match attribute {
            Some(a) => self.document.dom().attr(node, a).map(str::to_string),
            None => Some(self.document.node_value(node)),
        }
    }

    /// getAll($attribute): non-empty values of every node
    pub fn get_all(&self, attribute: Option<&str>) -> Vec<String> {
        self.nodes
            .iter()
            .filter_map(|&n| {
                if !self.document.dom().is_element(n) {
                    return if attribute.is_some() { None } else { Some(self.document.node_value(n)) };
                }
                match attribute {
                    Some(a) => self.document.dom().attr(n, a).map(str::to_string),
                    None => Some(self.document.node_value(n)),
                }
            })
            .filter(|v| !v.is_empty())
            .collect()
    }

    /// str($attribute)
    pub fn str(&self, attribute: Option<&str>) -> Option<String> {
        clean(&self.get(attribute)?, false)
    }

    /// strAll($attribute)
    pub fn str_all(&self, attribute: Option<&str>) -> Vec<String> {
        self.get_all(attribute).iter().filter_map(|v| clean(v, false)).collect()
    }

    /// int($attribute)
    pub fn int(&self, attribute: Option<&str>) -> Option<i64> {
        let v = self.get(attribute).filter(|v| !v.is_empty())?;
        let value = crate::json::Json::Str(v);
        crate::api_trait::is_numeric(&value).then(|| crate::api_trait::to_int(&value))
    }
}
