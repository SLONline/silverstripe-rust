//! CMSMenuItem (admin/code/CMSMenuItem.php)

use framework::view::value::raw2xml;

#[derive(Clone, Debug)]
pub struct CMSMenuItem {
    pub title: String,
    pub url: String,
    pub controller: Option<&'static str>,
    pub priority: f64,
    attributes: Vec<(String, String)>,
    pub icon_class: Option<String>,
}

impl CMSMenuItem {
    /// CMSMenuItem::__construct()
    pub fn new(title: String, url: String, controller: Option<&'static str>, priority: f64, icon_class: Option<String>) -> CMSMenuItem {
        CMSMenuItem { title, url, controller, priority, attributes: vec![], icon_class }
    }

    /// CMSMenuItem::setAttributes()
    pub fn set_attributes(&mut self, attributes: Vec<(String, String)>) {
        self.attributes = attributes;
    }

    /// CMSMenuItem::getAttributesHTML(): `name="value"` pairs, empty values dropped
    pub fn get_attributes_html(&self) -> String {
        self.attributes
            .iter()
            .filter(|(_, v)| !v.is_empty())
            .map(|(k, v)| format!("{}=\"{}\"", raw2xml(k), raw2xml(v)))
            .collect::<Vec<_>>()
            .join(" ")
    }
}
