//! GridFieldSudoMode (framework/src/Forms/GridField/GridFieldSudoMode.php) – the sudo mode
//! password row of a read-only GridField whose form does not ask for sudo mode itself.

use std::any::Any;
use std::collections::HashMap;

use crate::array_data::ArrayData;
use crate::forms::sudo_mode_password_field::SudoModePasswordField;
use crate::view::render::Renderer;
use crate::view::value::Value;

use super::grid_field::{render_with, GridField, GridFieldComponent};

/// PHP class name (`SilverStripe\Forms\GridField\GridFieldSudoMode`).
pub const CLASS: &str = "SilverStripe\\Forms\\GridField\\GridFieldSudoMode";

/// `GridFieldSudoMode`: the sudo mode password row of a read-only GridField.
pub struct GridFieldSudoMode {
    /// `$gridField->Title()`
    pub section_title: String,
    /// The GridField's column count (the row's colspan).
    pub column_count: usize,
}

impl GridFieldComponent for GridFieldSudoMode {
    fn class(&self) -> &'static str {
        CLASS
    }

    fn html_fragments(&self, gf: &GridField, r: &Renderer) -> Option<Vec<(String, String)>> {
        if gf.form_requires_sudo_mode {
            return Some(vec![]);
        }
        let mut field = SudoModePasswordField::new();
        field.initially_collapsed = true;
        field.for_grid_field = true;
        field.section_title = self.section_title.clone();
        let field = crate::forms::form_field::rc(field);
        let holder = field.borrow().field_holder(r, Default::default());
        let data = ArrayData::new([("ColumnCount", Value::Int(self.column_count as i64)), ("SudoPasswordField", Value::html(holder))]);
        Some(vec![("header".into(), render_with(r, &[CLASS], data.value(), HashMap::new()))])
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
