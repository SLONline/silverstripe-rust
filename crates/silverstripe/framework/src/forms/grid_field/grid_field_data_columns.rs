//! GridFieldDataColumns (framework/src/Forms/GridField/GridFieldDataColumns.php) – a column per
//! display field (summaryFields() by default).

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::view::dbfield::nl2br;
use crate::view::render::Renderer;
use crate::view::value::{raw2xml, Value};

use super::grid_field::{GridField, GridFieldComponent, GridRecord};

/// PHP class name (`SilverStripe\Forms\GridField\GridFieldDataColumns`).
pub const CLASS: &str = "SilverStripe\\Forms\\GridField\\GridFieldDataColumns";

/// setFieldFormatting() callback: (value, record) → HTML
pub type Formatter = Rc<dyn Fn(&str, &Rc<dyn GridRecord>, &Renderer) -> String>;
/// a display field `callback`: (record, column) → value
pub type ColumnCallback = Rc<dyn Fn(&Rc<dyn GridRecord>, &str, &Renderer) -> Value>;

/// `GridFieldDataColumns`: a column per display field.
pub struct GridFieldDataColumns {
    /// setDisplayFields(): column → title (empty: summaryFields())
    pub display_fields: Vec<(String, String)>,
    /// Display field callbacks (`'callback'` in setDisplayFields()): column → callback.
    pub callbacks: Vec<(String, ColumnCallback)>,
    /// `setFieldFormatting()`: column → formatter.
    pub field_formatting: Vec<(String, Formatter)>,
    /// setFieldCasting(): column → `Class->method` or a DBField class (`HTMLFragment`)
    pub field_casting: Vec<(String, String)>,
    /// `setDisplayStatusFlags()`: append the record's status flags to a column.
    pub display_status_flags: bool,
    /// `setColumnsForStatusFlag()`: the columns that may show the status flags (the first display field in this list gets them).
    pub columns_for_status_flag: Vec<String>,
    status_flag_column: RefCell<Option<String>>,
    /// setDoEscapeFields()
    pub do_escape_fields: Cell<bool>,
}

impl Default for GridFieldDataColumns {
    fn default() -> Self {
        GridFieldDataColumns {
            display_fields: vec![],
            callbacks: vec![],
            field_formatting: vec![],
            field_casting: vec![],
            display_status_flags: true,
            columns_for_status_flag: vec!["Title".into(), "Name".into()],
            status_flag_column: RefCell::new(None),
            do_escape_fields: Cell::new(true),
        }
    }
}

impl GridFieldDataColumns {
    /// getDisplayFields()
    pub fn display_fields(&self, gf: &GridField) -> Vec<(String, String)> {
        if self.display_fields.is_empty() {
            gf.model.summary_fields.clone()
        } else {
            self.display_fields.clone()
        }
    }

    /// castValue(): DB fields render through forTemplate() / Nice(), plain values are escaped
    /// (unless setDoEscapeFields(false))
    fn cast_value(&self, value: &Value, r: &Renderer) -> String {
        let escape = self.do_escape_fields.get();
        match value {
            Value::Null => String::new(),
            Value::Html(h) => h.to_string(),
            Value::Date(_) | Value::Datetime(_) => {
                let nice = value.call("nice", &[], r).map(|v| v.raw(r)).unwrap_or_default();
                if escape {
                    nl2br(&raw2xml(&nice))
                } else {
                    nice
                }
            }
            Value::Obj(_) => value.output(r),
            Value::Bool(b) => {
                if *b {
                    "1".into()
                } else {
                    String::new()
                }
            }
            other if escape => nl2br(&raw2xml(&other.raw(r))),
            other => other.raw(r),
        }
    }
}

impl GridFieldDataColumns {
    /// castValue() with a setFieldCasting() spec: `DBDatetime->Method` calls the method on the
    /// date value, an HTML DBField class keeps the value unescaped
    fn cast_with(&self, value: &Value, spec: &str, r: &Renderer) -> String {
        match spec.split_once("->") {
            Some((_, method)) => match value {
                Value::Null => String::new(),
                v => v.call(&method.to_ascii_lowercase(), &[], r).map(|res| raw2xml(&res.raw(r))).unwrap_or_default(),
            },
            None if matches!(spec, "HTMLFragment" | "HTMLText" | "HTMLVarchar") => value.raw(r),
            None => self.cast_value(value, r),
        }
    }
}

impl GridFieldComponent for GridFieldDataColumns {
    fn class(&self) -> &'static str {
        CLASS
    }

    fn is_column_provider(&self) -> bool {
        true
    }

    fn augment_columns(&self, gf: &GridField, columns: &mut Vec<String>) {
        for (col, _) in self.display_fields(gf) {
            if !columns.contains(&col) {
                columns.push(col.clone());
            }
            let mut sf = self.status_flag_column.borrow_mut();
            if sf.is_none() && self.columns_for_status_flag.contains(&col) {
                *sf = Some(col);
            }
        }
    }

    fn columns_handled(&self, gf: &GridField) -> Vec<String> {
        self.display_fields(gf).into_iter().map(|(c, _)| c).collect()
    }

    fn column_content(&self, _gf: &GridField, record: &Rc<dyn GridRecord>, column: &str, r: &Renderer) -> Option<String> {
        let value = match self.callbacks.iter().find(|(c, _)| c == column) {
            Some((_, cb)) => cb(record, column, r),
            None => record.field(column),
        };
        let mut value = match self.field_casting.iter().find(|(c, _)| c == column) {
            Some((_, spec)) => self.cast_with(&value, spec, r),
            None => self.cast_value(&value, r),
        };
        if let Some((_, f)) = self.field_formatting.iter().find(|(c, _)| c == column) {
            value = f(&value, record, r);
        }
        if self.display_status_flags && self.status_flag_column.borrow().as_deref() == Some(column) {
            value.push_str(&record.status_flag_markup("ss-gridfield-badge"));
        }
        Some(value)
    }

    fn column_attributes(&self, _gf: &GridField, _record: &Rc<dyn GridRecord>, column: &str) -> Vec<(String, String)> {
        let re = regex::Regex::new(r"[^\w]").unwrap();
        vec![("class".into(), format!("col-{}", re.replace_all(column, "-")))]
    }

    fn column_title(&self, gf: &GridField, column: &str) -> Option<String> {
        self.display_fields(gf).into_iter().find(|(c, _)| c == column).map(|(_, t)| t)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
