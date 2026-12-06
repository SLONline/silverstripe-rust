//! GridFieldEditButton (framework/src/Forms/GridField/GridFieldEditButton.php) – a link to the
//! editable detail form of the record; performReadonlyTransformation() swaps it for a
//! GridFieldViewButton.

use std::any::Any;
use std::collections::HashMap;
use std::rc::Rc;

use crate::array_data::ArrayData;
use crate::control::join_links;
use crate::json::Json;
use crate::view::render::Renderer;
use crate::view::value::Value;

use super::grid_field::{render_with, ActionMenuItem, GridField, GridFieldComponent, GridRecord};

/// PHP class name (`SilverStripe\Forms\GridField\GridFieldEditButton`).
pub const CLASS: &str = "SilverStripe\\Forms\\GridField\\GridFieldEditButton";

/// `GridFieldEditButton`: the edit link of a row.
pub struct GridFieldEditButton {
    /// `$extraClass` keys
    pub extra_class: Vec<String>,
}

impl Default for GridFieldEditButton {
    fn default() -> Self {
        GridFieldEditButton {
            extra_class: ["grid-field__icon-action--hidden-on-hover", "btn--icon-large", "action-menu--handled", "font-icon-edit"].iter().map(|s| s.to_string()).collect(),
        }
    }
}

impl GridFieldEditButton {
    /// getExtraClass()
    pub fn get_extra_class(&self) -> String {
        self.extra_class.join(" ")
    }
}

impl ActionMenuItem for GridFieldEditButton {
    fn title(&self, _gf: &GridField, _record: &Rc<dyn GridRecord>, _column: &str, r: &Renderer) -> String {
        r.engine.translate(&format!("{CLASS}.EDIT"), "Edit")
    }

    fn group(&self, _gf: &GridField, _record: &Rc<dyn GridRecord>, _column: &str) -> Option<String> {
        Some("Default".into())
    }

    fn extra_data(&self, _gf: &GridField, _record: &Rc<dyn GridRecord>, _column: &str) -> Json {
        Json::Map(vec![("classNames".into(), Json::str("action-detail edit-link")), ("icon".into(), Json::str("edit"))])
    }

    fn url(&self, gf: &GridField, record: &Rc<dyn GridRecord>, _column: &str) -> Option<String> {
        let link = join_links(&[&gf.link("item"), &record.id().to_string(), "edit"]);
        Some(gf.add_all_state_to_url(&link))
    }
}

impl GridFieldComponent for GridFieldEditButton {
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

    /// No permission checks, handled through GridFieldDetailForm, which can make the form readonly if no edit
    /// permissions are available.
    fn column_content(&self, gf: &GridField, record: &Rc<dyn GridRecord>, column: &str, r: &Renderer) -> Option<String> {
        let data = ArrayData::new([
            ("Title", Value::text(self.title(gf, record, column, r))),
            ("Link", Value::text(self.url(gf, record, column).unwrap_or_default())),
            ("ExtraClass", Value::text(self.get_extra_class())),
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
