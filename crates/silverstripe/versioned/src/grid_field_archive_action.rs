//! `SilverStripe\Versioned\GridFieldArchiveAction` (versioned/src/GridFieldArchiveAction.php) – the "Archive" button of a versioned
//! record in a GridField; it replaces the "Delete" button of a versioned list (deleting a published record
//! would leave no way to unpublish it).

use std::any::Any;
use std::rc::Rc;

use framework::forms::grid_field::grid_field::{ActionMenuItem, GridActionContext, GridField, GridFieldComponent, GridRecord};
use framework::forms::grid_field::grid_field_delete_action::{validation_error, GridFieldDeleteAction, CLASS as DELETE_ACTION};
use framework::forms::grid_field::grid_field_form_action::GridFieldFormAction;
use framework::json::Json;
use framework::orm::data_object::{DataObject, OrmError};
use framework::php_serialize::{Key, PhpValue};
use framework::view::render::Renderer;

use crate::versioned as v;

/// The PHP class name of GridFieldArchiveAction.
pub const CLASS: &str = "SilverStripe\\Versioned\\GridFieldArchiveAction";

/// `GridFieldArchiveAction`.
#[derive(Default)]
pub struct GridFieldArchiveAction;

impl GridFieldArchiveAction {
    /// getArchiveAction(): None for a record that isn't versioned or can't be deleted
    pub fn archive_action(&self, record: &Rc<dyn GridRecord>, r: &Renderer) -> Option<GridFieldFormAction> {
        if v::versioned_of(&record.class_name()).is_none() || !record.can_delete() {
            return None;
        }
        let title = r.engine.translate(&format!("{CLASS}.Archive"), "Archive");
        let mut a = GridFieldFormAction::new(
            &format!("ArchiveRecord{}", record.id()),
            "",
            "archiverecord",
            PhpValue::Array(vec![(Key::Str("RecordID".into()), PhpValue::Int(record.id()))]),
        )
        .add_extra_class("action--archive btn--icon-md btn--no-text grid-field__icon-action action-menu--handled")
        .set_attribute("classNames", "action--archive")
        // setDescription(): the title attribute
        .set_attribute("title", &title)
        .set_attribute("aria-label", &title);
        a.icon = Some("box".into());
        Some(a)
    }
}

impl ActionMenuItem for GridFieldArchiveAction {
    /// getTitle(): the action's title attribute, else "Delete"
    fn title(&self, _gf: &GridField, record: &Rc<dyn GridRecord>, _column: &str, r: &Renderer) -> String {
        match self.archive_action(record, r) {
            // the title attribute setDescription() gave it
            Some(_) => r.engine.translate(&format!("{CLASS}.Archive"), "Archive"),
            None => r.engine.translate(&format!("{CLASS}.Delete"), "Delete"),
        }
    }

    fn group(&self, _gf: &GridField, record: &Rc<dyn GridRecord>, _column: &str) -> Option<String> {
        (v::versioned_of(&record.class_name()).is_some() && record.can_delete()).then(|| "Default".into())
    }

    fn extra_data(&self, _gf: &GridField, _record: &Rc<dyn GridRecord>, _column: &str) -> Json {
        Json::Null
    }

    /// `$field->getAttributes()` of the archive action, null without one
    fn extra_data_with(&self, gf: &GridField, record: &Rc<dyn GridRecord>, _column: &str, r: &Renderer) -> Json {
        let Some(field) = self.archive_action(record, r) else { return Json::Null };
        let mut out: Vec<(String, Json)> = vec![];
        for (k, val) in field.attributes(gf) {
            let j = match k.as_str() {
                // FormAction: `$this->Title()` is false, isReadonly() || isDisabled()
                "value" if val.is_empty() => Json::Bool(false),
                "disabled" => Json::Bool(!val.is_empty()),
                _ => Json::Str(val),
            };
            out.push((k.clone(), j));
            if k == "disabled" {
                out.push(("readonly".into(), Json::Bool(false)));
                out.push(("autofocus".into(), Json::Bool(false)));
            }
        }
        Json::Map(out)
    }

    fn url(&self, _gf: &GridField, _record: &Rc<dyn GridRecord>, _column: &str) -> Option<String> {
        None
    }
}

impl GridFieldComponent for GridFieldArchiveAction {
    fn class(&self) -> &'static str {
        CLASS
    }

    fn is_column_provider(&self) -> bool {
        true
    }

    /// augmentColumns(): a versioned list loses its "Delete" buttons (not the "unlink" ones)
    fn augment_columns(&self, gf: &GridField, columns: &mut Vec<String>) {
        if v::versioned_of(&gf.model.class).is_some() {
            gf.components.borrow_mut().retain(|c| {
                c.class() != DELETE_ACTION || c.as_any().downcast_ref::<GridFieldDeleteAction>().is_some_and(|d| d.remove_relation)
            });
        }
        if !columns.iter().any(|c| c == "Actions") {
            columns.push("Actions".into());
        }
    }

    fn columns_handled(&self, _gf: &GridField) -> Vec<String> {
        vec!["Actions".into()]
    }

    fn column_content(&self, gf: &GridField, record: &Rc<dyn GridRecord>, _column: &str, r: &Renderer) -> Option<String> {
        self.archive_action(record, r).map(|a| a.field(gf, r))
    }

    fn column_attributes(&self, _gf: &GridField, _record: &Rc<dyn GridRecord>, _column: &str) -> Vec<(String, String)> {
        vec![("class".into(), "grid-field__col-compact".into())]
    }

    fn column_title(&self, _gf: &GridField, column: &str) -> Option<String> {
        (column == "Actions").then(String::new)
    }

    fn actions(&self, _gf: &GridField) -> Vec<String> {
        vec!["archiverecord".into()]
    }

    /// handleAction(): archive the record (doArchive())
    fn handle_action(&self, gf: &GridField, action: &str, args: &PhpValue, _data: &[(String, String)], ctx: &GridActionContext) -> Result<(), OrmError> {
        if action != "archiverecord" {
            return Ok(());
        }
        let id = args.get("RecordID").map(|v| v.to_int()).unwrap_or(0);
        let Some(item) = gf.list.iter().find(|r| r.id() == id) else { return Ok(()) };
        if !item.can_delete() {
            return Err(validation_error(&ctx.i18n.t(&format!("{CLASS}.ArchivePermissionsFailure"), "No archive permissions", &[])));
        }
        if let Some(mut obj) = DataObject::get_by_id(ctx.ds, &item.class_name(), id)? {
            v::do_archive(ctx.ds, &mut obj)?;
        }
        Ok(())
    }

    fn action_menu_item(&self) -> Option<&dyn ActionMenuItem> {
        Some(self)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
