//! GridFieldAddNewButton (framework/src/Forms/GridField/GridFieldAddNewButton.php) – the "Add new …"
//! link to `item/new`.

use std::any::Any;
use std::collections::HashMap;

use crate::array_data::ArrayData;
use crate::control::join_links;
use crate::view::render::Renderer;
use crate::view::value::Value;

use super::grid_field::{render_with, GridField, GridFieldComponent};

/// PHP class name (`SilverStripe\Forms\GridField\GridFieldAddNewButton`).
pub const CLASS: &str = "SilverStripe\\Forms\\GridField\\GridFieldAddNewButton";

/// `GridFieldAddNewButton`: the "Add new" link to `item/new`.
pub struct GridFieldAddNewButton {
    /// `$targetFragment`: the GridField fragment the component renders into (e.g. `before`, `buttons-before-left`).
    pub target_fragment: String,
    /// `singleton($modelClass)->canCreate(null, $context)` of the current user
    pub can_create: bool,
    /// `singleton($modelClass)->i18n_singular_name()`
    pub singular_name: String,
    /// setButtonName()
    pub button_name: Option<String>,
}

impl GridFieldAddNewButton {
    /// `GridFieldAddNewButton::__construct($targetFragment)`, with the create permission and singular name the PHP class looks up itself.
    pub fn new(target_fragment: &str, can_create: bool, singular_name: &str) -> GridFieldAddNewButton {
        GridFieldAddNewButton { target_fragment: target_fragment.to_string(), can_create, singular_name: singular_name.to_string(), button_name: None }
    }
}

impl GridFieldComponent for GridFieldAddNewButton {
    fn class(&self) -> &'static str {
        CLASS
    }

    fn html_fragments(&self, gf: &GridField, r: &Renderer) -> Option<Vec<(String, String)>> {
        if !self.can_create {
            return Some(vec![]);
        }
        // provide a default button name, can be changed by calling setButtonName() on this component
        let button_name = self
            .button_name
            .clone()
            .unwrap_or_else(|| r.engine.t("SilverStripe\\Forms\\GridField\\GridField.AddNew", "Add new {name}", &[("name", self.singular_name.clone())]));
        let data = ArrayData::new([("NewLink", Value::text(join_links(&[&gf.link("item"), "new"]))), ("ButtonName", Value::text(button_name))]);
        Some(vec![(self.target_fragment.clone(), render_with(r, &[CLASS], data.value(), HashMap::new()))])
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
