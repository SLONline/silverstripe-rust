//! GridFieldViewButton (framework/src/Forms/GridField/GridFieldViewButton.php) – a link to the
//! read-only detail form of the record.

use std::any::Any;
use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;

use crate::array_data::ArrayData;
use crate::control::join_links;
use crate::json::Json;
use crate::view::render::Renderer;
use crate::view::value::Value;

use super::grid_field::{render_with, ActionMenuItem, GridField, GridFieldComponent, GridRecord};

/// PHP class name (`SilverStripe\Forms\GridField\GridFieldViewButton`).
pub const CLASS: &str = "SilverStripe\\Forms\\GridField\\GridFieldViewButton";

/// `GridFieldViewButton`: the view link of a row.
pub struct GridFieldViewButton {
    /// Append `/view` to the link (`$suffixViewToUrl`, true by default).
    pub suffix_view_to_url: Cell<bool>,
}

impl Default for GridFieldViewButton {
    fn default() -> Self {
        GridFieldViewButton { suffix_view_to_url: Cell::new(true) }
    }
}

impl ActionMenuItem for GridFieldViewButton {
    fn title(&self, _gf: &GridField, _record: &Rc<dyn GridRecord>, _column: &str, r: &Renderer) -> String {
        r.engine.translate(&format!("{CLASS}.VIEW"), "View")
    }

    fn group(&self, _gf: &GridField, _record: &Rc<dyn GridRecord>, _column: &str) -> Option<String> {
        Some("Default".into())
    }

    fn extra_data(&self, _gf: &GridField, _record: &Rc<dyn GridRecord>, _column: &str) -> Json {
        Json::Map(vec![("classNames".into(), Json::str("action-detail view-link")), ("icon".into(), Json::str("eye"))])
    }

    fn url(&self, gf: &GridField, record: &Rc<dyn GridRecord>, _column: &str) -> Option<String> {
        let id = record.id().to_string();
        let mut parts = vec![gf.link("item"), id];
        if self.suffix_view_to_url.get() {
            parts.push("view".into());
        }
        let refs: Vec<&str> = parts.iter().map(String::as_str).collect();
        Some(gf.add_all_state_to_url(&join_links(&refs)))
    }
}

impl GridFieldComponent for GridFieldViewButton {
    fn class(&self) -> &'static str {
        CLASS
    }

    fn is_column_provider(&self) -> bool {
        true
    }

    fn augment_columns(&self, _gf: &GridField, columns: &mut Vec<String>) {
        if !columns.iter().any(|c| c == "Actions") {
            columns.push("Actions".into());
        }
    }

    fn columns_handled(&self, _gf: &GridField) -> Vec<String> {
        vec!["Actions".into()]
    }

    fn column_content(&self, gf: &GridField, record: &Rc<dyn GridRecord>, column: &str, r: &Renderer) -> Option<String> {
        if !record.can_view() {
            return None;
        }
        let data = ArrayData::new([
            ("Title", Value::text(self.title(gf, record, column, r))),
            ("Link", Value::text(self.url(gf, record, column).unwrap_or_default())),
        ]);
        Some(render_with(r, &[CLASS], data.value(), HashMap::new()))
    }

    fn column_attributes(&self, _gf: &GridField, _record: &Rc<dyn GridRecord>, _column: &str) -> Vec<(String, String)> {
        vec![("class".into(), "grid-field__col-compact".into())]
    }

    fn action_menu_item(&self) -> Option<&dyn ActionMenuItem> {
        Some(self)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
