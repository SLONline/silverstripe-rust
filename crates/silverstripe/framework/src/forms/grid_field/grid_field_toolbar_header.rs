//! GridFieldToolbarHeader (framework/src/Forms/GridField/GridFieldToolbarHeader.php) – the title
//! row with the `toolbar-header-left/right` fragments.

use std::any::Any;
use std::collections::HashMap;
use std::rc::Rc;

use crate::view::render::Renderer;
use crate::view::value::Value;

use super::grid_field::{render_with, GridField, GridFieldComponent};

/// PHP class name (`SilverStripe\Forms\GridField\GridFieldToolbarHeader`).
pub const CLASS: &str = "SilverStripe\\Forms\\GridField\\GridFieldToolbarHeader";

/// `GridFieldToolbarHeader`: the title row.
pub struct GridFieldToolbarHeader;

impl GridFieldComponent for GridFieldToolbarHeader {
    fn class(&self) -> &'static str {
        CLASS
    }

    fn html_fragments(&self, gf: &GridField, r: &Renderer) -> Option<Vec<(String, String)>> {
        // `$gridField->renderWith()`: the field is the scope (borrowed view of it)
        let scope = Value::Obj(Rc::new(ToolbarScope { columns: gf.column_count(), title: gf.title.clone() }));
        Some(vec![("header".into(), render_with(r, &[CLASS], scope, HashMap::new()))])
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

struct ToolbarScope {
    columns: usize,
    title: Option<String>,
}

impl crate::view::value::ViewData for ToolbarScope {
    fn lookup(&self, name: &str, _args: &[Value], _r: &Renderer) -> Option<Value> {
        Some(match name {
            "columncount" | "getcolumncount" => Value::Int(self.columns as i64),
            "title" => match &self.title {
                Some(t) => Value::text(t.as_str()),
                None => Value::Bool(false),
            },
            _ => return None,
        })
    }
}
