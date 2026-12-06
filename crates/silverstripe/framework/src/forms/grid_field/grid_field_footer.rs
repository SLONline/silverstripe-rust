//! GridFieldFooter (framework/src/Forms/GridField/GridFieldFooter.php) – the `footer` fragment: the record count
//! ("1 - N of N") and an optional message.

use std::any::Any;
use std::collections::HashMap;

use crate::array_data::ArrayData;
use crate::view::render::Renderer;
use crate::view::value::Value;

use super::grid_field::{render_with, GridField, GridFieldComponent};

/// PHP class name (`SilverStripe\Forms\GridField\GridFieldFooter`).
pub const CLASS: &str = "SilverStripe\\Forms\\GridField\\GridFieldFooter";

/// `GridFieldFooter`: the record count row and an optional message.
pub struct GridFieldFooter {
    /// $message (null when empty)
    pub message: Option<String>,
    /// $showrecordcount
    pub show_record_count: bool,
}

impl GridFieldFooter {
    /// __construct($message = null, $showrecordcount = true)
    pub fn new(message: Option<&str>, show_record_count: bool) -> GridFieldFooter {
        GridFieldFooter { message: message.filter(|m| !m.is_empty()).map(str::to_string), show_record_count }
    }
}

impl Default for GridFieldFooter {
    fn default() -> GridFieldFooter {
        GridFieldFooter::new(None, true)
    }
}

impl GridFieldComponent for GridFieldFooter {
    fn class(&self) -> &'static str {
        CLASS
    }

    /// getHTMLFragments(): the template with the count of the (unmanipulated) list and the column count
    fn html_fragments(&self, gf: &GridField, r: &Renderer) -> Option<Vec<(String, String)>> {
        let count = gf.list.len() as i64;
        let data = ArrayData::new([
            ("ShowRecordCount", Value::Bool(self.show_record_count)),
            ("Message", self.message.clone().map(Value::text).unwrap_or(Value::Null)),
            ("FirstShownRecord", Value::Int(1)),
            ("LastShownRecord", Value::Int(count)),
            ("NumRecords", Value::Int(count)),
        ]);
        let mut overlay = HashMap::new();
        overlay.insert("colspan".to_string(), Value::Int(gf.column_count() as i64));
        Some(vec![("footer".into(), render_with(r, &[CLASS], data.value(), overlay))])
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
