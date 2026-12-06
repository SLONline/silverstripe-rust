//! GridFieldLevelup (framework/src/Forms/GridField/GridFieldLevelup.php) – the "navigate up a
//! level" link of a hierarchical list.

use std::any::Any;

use crate::view::render::Renderer;

use super::grid_field::{create_tag, GridField, GridFieldComponent};

/// PHP class name (`SilverStripe\Forms\GridField\GridFieldLevelup`).
pub const CLASS: &str = "SilverStripe\\Forms\\GridField\\GridFieldLevelup";

/// `GridFieldLevelup`: the "navigate up a level" link.
pub struct GridFieldLevelup {
    /// the record whose children are listed
    pub current_id: i64,
    /// its parent's ID (`$modelObj->getParent()->ID`, 0 at the top level)
    pub parent_id: i64,
    /// setLinkSpec(): sprintf() pattern with the parent ID
    pub link_spec: String,
    /// setAttributes()
    pub attributes: Vec<(String, String)>,
}

impl GridFieldComponent for GridFieldLevelup {
    fn class(&self) -> &'static str {
        CLASS
    }

    fn html_fragments(&self, _gf: &GridField, r: &Renderer) -> Option<Vec<(String, String)>> {
        if self.current_id == 0 {
            return None;
        }
        let text = r.engine.translate(&format!("{CLASS}.NavigateUp"), "Navigate up a level");
        let mut attrs: Vec<(&str, Option<String>)> = self.attributes.iter().map(|(k, v)| (k.as_str(), Some(v.clone()))).collect();
        let fixed = [
            ("href", self.link_spec.replacen("%d", &self.parent_id.to_string(), 1)),
            ("class", "cms-panel-link ss-ui-button font-icon-level-up no-text grid-levelup".to_string()),
            ("title", text.clone()),
            ("aria-label", text),
        ];
        for (k, v) in fixed {
            match attrs.iter_mut().find(|(ak, _)| *ak == k) {
                Some(e) => e.1 = Some(v),
                None => attrs.push((k, Some(v))),
            }
        }
        // GridFieldLevelup.ss: $UpLink
        Some(vec![("before".into(), create_tag("a", &attrs, ""))])
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
