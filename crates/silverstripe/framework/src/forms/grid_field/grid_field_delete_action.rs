//! GridFieldDeleteAction (framework/src/Forms/GridField/GridFieldDeleteAction.php) – the delete (or
//! unlink) button of a row and its action menu item.
//!
//! handleAction() deletes the record or removes it from the GridField's ORM list (`GridField::list_source`).

use std::any::Any;
use std::rc::Rc;

use crate::json::Json;
use crate::php_serialize::{Key, PhpValue};
use crate::view::render::Renderer;

use crate::forms::validation::{ValidationResult, TYPE_ERROR};
use crate::orm::data_object::{DataObject, OrmError};
use crate::orm::many_many_list::ManyManyList;

use super::grid_field::{ActionMenuItem, GridActionContext, GridField, GridFieldComponent, GridList, GridRecord};
use super::grid_field_form_action::GridFieldFormAction;

/// PHP class name (`SilverStripe\Forms\GridField\GridFieldDeleteAction`).
pub const CLASS: &str = "SilverStripe\\Forms\\GridField\\GridFieldDeleteAction";

/// `GridFieldDeleteAction`: the delete or unlink button of a row.
pub struct GridFieldDeleteAction {
    /// `$removeRelation`: unlink the record from the relation instead of deleting it.
    pub remove_relation: bool,
}

impl GridFieldDeleteAction {
    /// `GridFieldDeleteAction::__construct($removeRelation)`.
    pub fn new(remove_relation: bool) -> GridFieldDeleteAction {
        GridFieldDeleteAction { remove_relation }
    }

    /// getRemoveAction() with its title (the description)
    pub fn get_remove_action(&self, _gf: &GridField, record: &Rc<dyn GridRecord>, r: &Renderer) -> Option<(GridFieldFormAction, String)> {
        let args = PhpValue::Array(vec![(Key::Str("RecordID".into()), PhpValue::Int(record.id()))]);
        let (title, field) = if self.remove_relation {
            if !record.can_edit() {
                return None;
            }
            let title = r.engine.translate(&format!("{CLASS}.UnlinkRelation"), "Unlink");
            let mut field = GridFieldFormAction::new(&format!("UnlinkRelation{}", record.id()), "", "unlinkrelation", args)
                .add_extra_class("action--unlink btn btn--no-text btn--icon-md grid-field__icon-action gridfield-button-unlink action-menu--handled")
                .set_attribute("classNames", "action--unlink gridfield-button-unlink");
            field.icon = Some("link-broken".into());
            (title, field)
        } else {
            if !record.can_delete() {
                return None;
            }
            let title = r.engine.translate(&format!("{CLASS}.Delete"), "Delete");
            let mut field = GridFieldFormAction::new(&format!("DeleteRecord{}", record.id()), "", "deleterecord", args)
                .add_extra_class("action--delete btn--icon-md btn--no-text grid-field__icon-action action-menu--handled")
                .set_attribute("classNames", "action--delete");
            field.icon = Some("trash".into());
            (title, field)
        };
        // the action is created without the form: its ID has no form prefix
        // setDescription($title): FormAction::getAttributes() overrides the title with the description
        let field = field.set_attribute("aria-label", &title).set_attribute("title", &title);
        Some((field, title))
    }

    /// Whether getRemoveAction() returns an action: canEdit() to unlink, canDelete() to delete
    pub fn allowed(&self, record: &Rc<dyn GridRecord>) -> bool {
        if self.remove_relation {
            record.can_edit()
        } else {
            record.can_delete()
        }
    }

    /// The menu item data: FormField::getAttributes() of the action (with the FormField defaults)
    fn attributes_json(gf: &GridField, field: &GridFieldFormAction) -> Json {
        let mut out: Vec<(String, Json)> = vec![];
        for (k, v) in field.attributes(gf) {
            let j = match k.as_str() {
                // FormAction: `$this->Title()` is false, isReadonly() || isDisabled()
                "value" if v.is_empty() => Json::Bool(false),
                "disabled" => Json::Bool(!v.is_empty()),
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
}

impl ActionMenuItem for GridFieldDeleteAction {
    fn title(&self, gf: &GridField, record: &Rc<dyn GridRecord>, _column: &str, r: &Renderer) -> String {
        match self.get_remove_action(gf, record, r) {
            Some((_, title)) => title,
            None => r.engine.translate(&format!("{CLASS}.Delete"), "Delete"),
        }
    }

    fn group(&self, gf: &GridField, record: &Rc<dyn GridRecord>, _column: &str) -> Option<String> {
        // getRemoveAction() only depends on the permissions
        let _ = gf;
        self.allowed(record).then(|| "Default".to_string())
    }

    fn extra_data(&self, _gf: &GridField, _record: &Rc<dyn GridRecord>, _column: &str) -> Json {
        Json::Null
    }

    /// `$field->getAttributes()` of the remove action, null without one
    fn extra_data_with(&self, gf: &GridField, record: &Rc<dyn GridRecord>, _column: &str, r: &Renderer) -> Json {
        match self.get_remove_action(gf, record, r) {
            Some((field, _)) => Self::attributes_json(gf, &field),
            None => Json::Null,
        }
    }

    fn url(&self, _gf: &GridField, _record: &Rc<dyn GridRecord>, _column: &str) -> Option<String> {
        None
    }
}

impl GridFieldComponent for GridFieldDeleteAction {
    fn class(&self) -> &'static str {
        CLASS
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
        self.get_remove_action(gf, record, r).map(|(f, _)| f.field(gf, r))
    }

    fn column_attributes(&self, _gf: &GridField, _record: &Rc<dyn GridRecord>, _column: &str) -> Vec<(String, String)> {
        vec![("class".into(), "grid-field__col-compact".into())]
    }

    fn actions(&self, _gf: &GridField) -> Vec<String> {
        vec!["deleterecord".into(), "unlinkrelation".into()]
    }

    /// handleAction(): `$list->byID($arguments['RecordID'])`, then delete() it (canDelete()) or remove() it from
    /// the list (canEdit())
    fn handle_action(&self, gf: &GridField, action: &str, args: &PhpValue, _data: &[(String, String)], ctx: &GridActionContext) -> Result<(), OrmError> {
        if action != "deleterecord" && action != "unlinkrelation" {
            return Ok(());
        }
        let id = args.get("RecordID").map(|v| v.to_int()).unwrap_or(0);
        let Some(item) = gf.list.iter().find(|r| r.id() == id) else { return Ok(()) };
        if action == "deleterecord" {
            if !item.can_delete() {
                return Err(validation_error(&ctx.i18n.t(&format!("{CLASS}.DeletePermissionsFailure"), "No delete permissions", &[])));
            }
            if let Some(mut obj) = DataObject::get_by_id(ctx.ds, &item.class_name(), id)? {
                obj.delete(ctx.ds)?;
            }
        } else {
            if !item.can_edit() {
                return Err(validation_error(&ctx.i18n.t(&format!("{CLASS}.EditPermissionsFailure"), "No permission to unlink record", &[])));
            }
            match &gf.list_source {
                Some(GridList::ManyMany { parent_class, parent_id, relation }) => {
                    if let Some(parent) = DataObject::get_by_id(ctx.ds, parent_class, *parent_id)? {
                        if let Some(list) = ManyManyList::for_relation(&parent, relation) {
                            list.remove_by_id(ctx.ds, id)?;
                        }
                    }
                }
                // HasManyList::removeByID(): the foreign key is cleared
                Some(GridList::HasMany { parent_class, relation, .. }) => {
                    if let Some((_, key)) = crate::orm::data_object_schema::DataObjectSchema::has_many_component(parent_class, relation) {
                        if let Some(mut obj) = DataObject::get_by_id(ctx.ds, &item.class_name(), id)? {
                            obj.set_field(&key, PhpValue::Null);
                            obj.write(ctx.ds)?;
                        }
                    }
                }
                // DataList::remove() deletes the record
                Some(GridList::DataList { .. }) => {
                    if let Some(mut obj) = DataObject::get_by_id(ctx.ds, &item.class_name(), id)? {
                        obj.delete(ctx.ds)?;
                    }
                }
                None => return Err(OrmError::logic("the GridField has no ORM list")),
            }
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

/// `new ValidationException($message)`
pub fn validation_error(message: &str) -> OrmError {
    let mut result = ValidationResult::new();
    result.add_error(message, TYPE_ERROR);
    OrmError::validation_plain(result)
}
