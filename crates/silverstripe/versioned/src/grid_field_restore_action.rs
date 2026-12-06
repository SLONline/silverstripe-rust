//! `SilverStripe\Versioned\GridFieldRestoreAction` (versioned/src/GridFieldRestoreAction.php) – the "Restore to draft"
//! button of an archived record (ArchiveAdmin lists).

use std::any::Any;
use std::rc::Rc;

use framework::forms::grid_field::grid_field::{ActionMenuItem, GridActionContext, GridField, GridFieldComponent, GridRecord, TRUE_ATTR};
use framework::orm::data_object::{DataObject, OrmError};
use framework::forms::grid_field::grid_field_form_action::GridFieldFormAction;
use framework::json::Json;
use framework::php_serialize::{Key, PhpValue};
use framework::view::render::Renderer;

/// The PHP class name of GridFieldRestoreAction.
pub const CLASS: &str = "SilverStripe\\Versioned\\GridFieldRestoreAction";
const RESTORE_ACTION: &str = "SilverStripe\\Versioned\\RestoreAction";

/// The record field telling RestoreAction::shouldRestoreToRoot() (the parent is not in draft)
pub const RESTORE_TO_ROOT_FIELD: &str = "RestoreToRoot";

/// `GridFieldRestoreAction`.
pub struct GridFieldRestoreAction {
    /// the class (a subclass such as GridFieldFileRestoreAction)
    pub class: &'static str,
    /// getRestoreAction() of a subclass: false hides the action
    pub shows_for: fn(&Rc<dyn GridRecord>) -> bool,
}

impl Default for GridFieldRestoreAction {
    fn default() -> Self {
        GridFieldRestoreAction { class: CLASS, shows_for: |_| true }
    }
}

/// the RestoreAction methods of a record without its own (Versioned::canRestoreToDraft(), writeToStage())
struct DefaultRestoreItem<'a> {
    ds: &'a framework::orm::DataStore,
}

impl crate::restore_action::RestoreItem for DefaultRestoreItem<'_> {
    fn can_restore_to_draft(&self, item: &DataObject) -> bool {
        crate::versioned::can_restore_to_draft(self.ds, item)
    }
    fn i18n_singular_name(&self, class: &str) -> String {
        class.rsplit('\\').next().unwrap_or(class).to_string()
    }
    fn cms_edit_link(&self, _record: &DataObject) -> Option<String> {
        None
    }
}

impl GridFieldRestoreAction {
    fn restore_to_root(record: &Rc<dyn GridRecord>) -> bool {
        matches!(record.field(RESTORE_TO_ROOT_FIELD), framework::view::value::Value::Bool(true))
    }

    /// getRestoreAction(): None when the record cannot be restored to draft
    pub fn restore_action(&self, record: &Rc<dyn GridRecord>, r: &Renderer) -> Option<GridFieldFormAction> {
        // canRestoreToDraft(): canEdit() of the archived version
        if !(self.shows_for)(record) || !record.can_edit() {
            return None;
        }
        let e = r.engine;
        let to_root = Self::restore_to_root(record);
        let (title, description) = if to_root {
            (
                e.translate(&format!("{RESTORE_ACTION}.RESTORE_TO_ROOT"), "Restore to draft at top level"),
                e.translate(&format!("{RESTORE_ACTION}.RESTORE_TO_ROOT_DESC"), "Restore the archived version to draft as a top level item"),
            )
        } else {
            (
                e.translate(&format!("{RESTORE_ACTION}.RESTORE"), "Restore to draft"),
                e.translate(&format!("{RESTORE_ACTION}.RESTORE_DESC"), "Restore the archived version to draft"),
            )
        };
        let mut a = GridFieldFormAction::new(
            &format!("Restore{}", record.id()),
            "",
            "restore",
            PhpValue::Array(vec![(Key::Str("RecordID".into()), PhpValue::Int(record.id()))]),
        )
        .add_extra_class("btn btn--no-text btn--icon-md grid-field__icon-action action-menu--handled action-restore")
        .set_attribute("classNames", "action-restore")
        .set_attribute("data-to-root", if to_root { TRUE_ATTR } else { "" })
        .set_attribute("aria-label", &title)
        // setDescription(): the title attribute
        .set_attribute("title", &description);
        a.icon = Some("back-in-time".into());
        Some(a)
    }
}

impl ActionMenuItem for GridFieldRestoreAction {
    fn title(&self, _gf: &GridField, _record: &Rc<dyn GridRecord>, _column: &str, r: &Renderer) -> String {
        r.engine.translate(&format!("{CLASS}.RESTORE"), "Restore to draft")
    }

    fn group(&self, _gf: &GridField, record: &Rc<dyn GridRecord>, _column: &str) -> Option<String> {
        ((self.shows_for)(record) && record.can_edit()).then(|| "Default".into())
    }

    fn extra_data(&self, _gf: &GridField, _record: &Rc<dyn GridRecord>, _column: &str) -> Json {
        Json::List(vec![])
    }

    /// `$field->getAttributes()` of the restore action, [] without one
    fn extra_data_with(&self, gf: &GridField, record: &Rc<dyn GridRecord>, _column: &str, r: &Renderer) -> Json {
        let Some(field) = self.restore_action(record, r) else { return Json::List(vec![]) };
        let mut out: Vec<(String, Json)> = vec![];
        for (k, v) in field.attributes(gf) {
            let j = match k.as_str() {
                // FormAction: `$this->Title()` is false, isReadonly() || isDisabled()
                "value" if v.is_empty() => Json::Bool(false),
                "disabled" => Json::Bool(!v.is_empty()),
                "data-to-root" => Json::Bool(v == TRUE_ATTR),
                _ => Json::Str(v),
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

impl GridFieldComponent for GridFieldRestoreAction {
    fn class(&self) -> &'static str {
        self.class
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

    fn column_content(&self, gf: &GridField, record: &Rc<dyn GridRecord>, _column: &str, r: &Renderer) -> Option<String> {
        self.restore_action(record, r).map(|a| a.field(gf, r))
    }

    fn column_attributes(&self, _gf: &GridField, _record: &Rc<dyn GridRecord>, _column: &str) -> Vec<(String, String)> {
        vec![("class".into(), "grid-field__col-compact".into())]
    }

    fn column_title(&self, _gf: &GridField, column: &str) -> Option<String> {
        (column == "Actions").then(String::new)
    }

    fn actions(&self, _gf: &GridField) -> Vec<String> {
        vec!["restore".into()]
    }

    /// handleAction(): restore the archived record to draft (RestoreAction::restore()); the message headers
    /// (X-Message-Text / X-Message-Type) need a form controller, which the action context doesn't carry
    fn handle_action(
        &self,
        gf: &GridField,
        action: &str,
        args: &PhpValue,
        _data: &[(String, String)],
        ctx: &GridActionContext,
    ) -> Result<(), OrmError> {
        if action != "restore" {
            return Ok(());
        }
        let id = args.get("RecordID").map(|v| v.to_int()).unwrap_or(0);
        let Some(item) = gf.list.iter().find(|r| r.id() == id) else { return Ok(()) };
        let Some(item) = crate::versioned::get_latest_version(ctx.ds, &item.class_name(), id)? else { return Ok(()) };
        let methods = DefaultRestoreItem { ds: ctx.ds };
        if let Err(e) = crate::restore_action::RestoreAction::restore(ctx.ds, ctx.i18n, &item, &methods) {
            return Err(OrmError::logic(e.message));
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
