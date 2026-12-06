//! GridFieldButtonRow (framework/src/Forms/GridField/GridFieldButtonRow.php) – a row with
//! `buttons-<target>-left` and `buttons-<target>-right` fragments.

use std::any::Any;
use std::collections::HashMap;

use crate::array_data::ArrayData;
use crate::view::render::Renderer;
use crate::view::value::Value;

use super::grid_field::{render_with, GridField, GridFieldComponent};

/// PHP class name (`SilverStripe\Forms\GridField\GridFieldButtonRow`).
pub const CLASS: &str = "SilverStripe\\Forms\\GridField\\GridFieldButtonRow";

/// `GridFieldButtonRow`: a row for left/right button fragments.
pub struct GridFieldButtonRow {
    /// `$targetFragment`: the GridField fragment the component renders into (e.g. `before`, `buttons-before-left`).
    pub target_fragment: String,
}

impl GridFieldButtonRow {
    /// `GridFieldButtonRow::__construct($targetFragment)`.
    pub fn new(target_fragment: &str) -> GridFieldButtonRow {
        GridFieldButtonRow { target_fragment: target_fragment.to_string() }
    }
}

impl GridFieldComponent for GridFieldButtonRow {
    fn class(&self) -> &'static str {
        CLASS
    }

    fn html_fragments(&self, _gf: &GridField, r: &Renderer) -> Option<Vec<(String, String)>> {
        let t = &self.target_fragment;
        let data = ArrayData::new([
            ("TargetFragmentName", Value::text(t.as_str())),
            ("LeftFragment", Value::html(format!("$DefineFragment(buttons-{t}-left)"))),
            ("RightFragment", Value::html(format!("$DefineFragment(buttons-{t}-right)"))),
        ]);
        Some(vec![(t.clone(), render_with(r, &[CLASS], data.value(), HashMap::new()))])
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
