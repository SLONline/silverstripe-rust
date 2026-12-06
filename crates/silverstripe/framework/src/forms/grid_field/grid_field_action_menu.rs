//! GridField_ActionMenu (framework/src/Forms/GridField/GridField_ActionMenu.php) – the "Actions"
//! column with the React action menu of the GridField_ActionMenuItem components.

use std::any::Any;
use std::collections::HashMap;
use std::rc::Rc;

use crate::array_data::ArrayData;
use crate::json::Json;
use crate::php_serialize::PhpValue;
use crate::view::render::Renderer;
use crate::view::value::Value;

use super::grid_field::{render_with, GridField, GridFieldComponent, GridRecord};

/// PHP class name (`SilverStripe\Forms\GridField\GridField_ActionMenu`).
pub const CLASS: &str = "SilverStripe\\Forms\\GridField\\GridField_ActionMenu";

/// `GridField_ActionMenu`: the `Actions` column with the action menu.
pub struct GridFieldActionMenu;

fn items(gf: &GridField) -> Vec<Rc<dyn GridFieldComponent>> {
    gf.components().into_iter().filter(|c| c.action_menu_item().is_some()).collect()
}

impl GridFieldComponent for GridFieldActionMenu {
    fn class(&self) -> &'static str {
        CLASS
    }

    fn is_column_provider(&self) -> bool {
        true
    }

    fn augment_columns(&self, gf: &GridField, columns: &mut Vec<String>) {
        if !columns.iter().any(|c| c == "Actions") && !items(gf).is_empty() {
            columns.push("Actions".into());
        }
    }

    fn columns_handled(&self, _gf: &GridField) -> Vec<String> {
        vec!["Actions".into()]
    }

    fn column_content(&self, gf: &GridField, record: &Rc<dyn GridRecord>, column: &str, r: &Renderer) -> Option<String> {
        let items = items(gf);
        if items.is_empty() {
            return None;
        }
        let mut schema = vec![];
        for c in &items {
            let item = c.action_menu_item().unwrap();
            let Some(group) = item.group(gf, record, column).filter(|g| !g.is_empty()) else { continue };
            let url = item.url(gf, record, column);
            schema.push(Json::Map(vec![
                ("type".into(), Json::str(if url.is_some() { "link" } else { "submit" })),
                ("title".into(), Json::str(item.title(gf, record, column, r))),
                ("url".into(), url.map(Json::Str).unwrap_or(Json::Null)),
                ("group".into(), Json::Str(group)),
                ("data".into(), item.extra_data_with(gf, record, column, r)),
            ]));
        }
        let data = ArrayData::new([("Schema", Value::text(Json::List(schema).encode()))]);
        Some(render_with(r, &[CLASS], data.value(), HashMap::new()))
    }

    fn column_attributes(&self, _gf: &GridField, _record: &Rc<dyn GridRecord>, _column: &str) -> Vec<(String, String)> {
        vec![("class".into(), "grid-field__col-compact action-menu".into())]
    }

    fn column_title(&self, _gf: &GridField, _column: &str) -> Option<String> {
        None
    }

    fn actions(&self, gf: &GridField) -> Vec<String> {
        let mut out = vec![];
        for c in items(gf) {
            out.extend(c.actions(gf));
        }
        out
    }

    fn handle_action(&self, gf: &GridField, action: &str, args: &PhpValue, data: &[(String, String)], ctx: &super::grid_field::GridActionContext) -> Result<(), crate::orm::data_object::OrmError> {
        for c in items(gf) {
            if c.actions(gf).iter().any(|a| a == action) {
                c.handle_action(gf, action, args, data, ctx)?;
            }
        }
        Ok(())
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
