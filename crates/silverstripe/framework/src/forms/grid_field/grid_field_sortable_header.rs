//! GridFieldSortableHeader (framework/src/Forms/GridField/GridFieldSortableHeader.php) – the
//! header row with a sort button per sortable column.

use std::any::Any;
use std::cmp::Ordering;
use std::collections::HashMap;
use std::rc::Rc;

use crate::array_data::ArrayData;
use crate::json::Json;
use crate::php_serialize::{Key, PhpValue};
use crate::view::render::Renderer;
use crate::view::value::{Value, ViewData};

use super::grid_field::{render_with, GridField, GridFieldComponent, GridFieldList};
use super::grid_field_form_action::GridFieldFormAction;
use super::grid_state::GridStateData;

/// PHP class name (`SilverStripe\Forms\GridField\GridFieldSortableHeader`).
pub const CLASS: &str = "SilverStripe\\Forms\\GridField\\GridFieldSortableHeader";

#[derive(Default)]
/// `GridFieldSortableHeader`: the header row with sort buttons.
pub struct GridFieldSortableHeader {
    /// setFieldSorting(): column → sort field
    pub field_sorting: Vec<(String, String)>,
}

/// the `SortColumn` and `SortDirection` state (an empty column: no sort)
pub fn state(gf: &GridField) -> (String, String) {
    gf.with_state(|s| {
        let h = s.child("GridFieldSortableHeader");
        let col = match h.get("SortColumn") {
            Some(Json::Str(c)) => c.clone(),
            Some(Json::Int(i)) => i.to_string(),
            _ => String::new(),
        };
        let dir = match h.get("SortDirection") {
            Some(Json::Str(d)) => d.clone(),
            _ => "asc".to_string(),
        };
        (col, dir)
    })
}

/// A header cell: the sort action or a LiteralField
#[derive(Clone)]
struct HeaderField {
    name: String,
    html: String,
    classes: Vec<String>,
}

impl ViewData for HeaderField {
    fn lookup(&self, name: &str, args: &[Value], r: &Renderer) -> Option<Value> {
        Some(match name {
            "getname" | "name" => Value::text(self.name.as_str()),
            "field" => Value::html(self.html.as_str()),
            "me" => Value::Obj(Rc::new(self.clone())),
            "hasclass" => {
                let c = args.first().map(|a| a.raw(r)).unwrap_or_default();
                Value::Bool(self.classes.iter().any(|e| *e == c))
            }
            _ => return None,
        })
    }
}

impl GridFieldComponent for GridFieldSortableHeader {
    fn class(&self) -> &'static str {
        CLASS
    }

    fn html_fragments(&self, gf: &GridField, r: &Renderer) -> Option<Vec<(String, String)>> {
        let (sort_column, sort_dir) = state(gf);
        let mut fields = vec![];
        for column in gf.columns() {
            let title = gf.column_title(&column);
            let field_name = column.replace('.', "-");
            let column_field = self.field_sorting.iter().find(|(c, s)| *c == column && !s.is_empty()).map(|(_, s)| s.clone()).unwrap_or(column.clone());
            let allow_sort = title.as_deref().is_some_and(|t| !t.is_empty()) && gf.model.sortable.iter().any(|s| *s == column_field);
            let title = title.unwrap_or_default();
            if allow_sort {
                let dir = if sort_column == column_field && sort_dir == "asc" { "desc" } else { "asc" };
                let mut action = GridFieldFormAction::new(
                    &format!("SetOrder{field_name}"),
                    &title,
                    &format!("sort{dir}"),
                    PhpValue::Array(vec![(Key::Str("SortColumn".into()), PhpValue::str(column_field.as_str()))]),
                )
                .add_extra_class("grid-field__sort");
                if sort_column == column_field {
                    action = action.add_extra_class("ss-gridfield-sorted");
                    action = action.add_extra_class(if sort_dir == "asc" { "ss-gridfield-sorted-asc" } else { "ss-gridfield-sorted-desc" });
                }
                fields.push(Value::Obj(Rc::new(HeaderField { name: action.name.clone(), html: action.field(gf, r), classes: action.extra_classes.clone() })));
            } else {
                fields.push(Value::Obj(Rc::new(HeaderField { name: field_name, html: format!("<span class=\"non-sortable\">{title}</span>"), classes: vec![] })));
            }
        }
        let data = ArrayData::new([("Fields", Value::List(Rc::new(fields)))]);
        Some(vec![("header".into(), render_with(r, &[&format!("{CLASS}_Row")], data.value(), HashMap::new()))])
    }

    fn is_data_manipulator(&self) -> bool {
        true
    }

    /// getManipulatedData(): `$dataList->sort($state->SortColumn, $state->SortDirection('asc'))` once the
    /// column is validated against the display fields and the field sorting (SQL injection)
    fn manipulate(&self, gf: &GridField, list: GridFieldList, r: &Renderer) -> GridFieldList {
        let (col, dir) = state(gf);
        if col.is_empty() {
            return list;
        }
        // Prevent SQL Injection by validating that SortColumn exists (PHP throws a LogicException)
        let display = gf.component::<super::grid_field_data_columns::GridFieldDataColumns>().and_then(|c| {
            c.as_any().downcast_ref::<super::grid_field_data_columns::GridFieldDataColumns>().map(|c| c.display_fields(gf))
        });
        let known = display.is_some_and(|d| d.iter().any(|(k, _)| *k == col)) || self.field_sorting.iter().any(|(_, s)| *s == col);
        if !known {
            return list;
        }
        // an invalid sort column of a DataList is an InvalidArgumentException in PHP
        list.clone().sort(&col, &dir, r).unwrap_or(list)
    }

    fn actions(&self, _gf: &GridField) -> Vec<String> {
        vec!["sortasc".into(), "sortdesc".into()]
    }

    fn handle_action(&self, gf: &GridField, action: &str, args: &PhpValue, _data: &[(String, String)], _ctx: &super::grid_field::GridActionContext) -> Result<(), crate::orm::data_object::OrmError> {
        let col = args.get("SortColumn").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let dir = match action {
            "sortasc" => "asc",
            "sortdesc" => "desc",
            _ => return Ok(()),
        };
        gf.with_state(|s| {
            let h = s.child("GridFieldSortableHeader");
            h.set("SortColumn", Json::Str(col));
            h.set("SortDirection", Json::str(dir));
        });
        Ok(())
    }

    fn init_default_state(&self, state: &mut GridStateData) {
        state.child("GridFieldSortableHeader").init_defaults(&[("SortColumn", Json::Null), ("SortDirection", Json::str("asc"))]);
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// ORDER BY of two column values (MySQL: NULL first, numbers numerically, strings case-insensitively)
pub fn compare(a: &Value, b: &Value, r: &Renderer) -> Ordering {
    match (a, b) {
        (Value::Null, Value::Null) => Ordering::Equal,
        (Value::Null, _) => Ordering::Less,
        (_, Value::Null) => Ordering::Greater,
        (Value::Int(x), Value::Int(y)) => x.cmp(y),
        _ => a.raw(r).to_lowercase().cmp(&b.raw(r).to_lowercase()),
    }
}
