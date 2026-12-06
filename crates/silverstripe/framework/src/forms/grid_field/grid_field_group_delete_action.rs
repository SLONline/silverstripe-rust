//! GridFieldGroupDeleteAction (framework/src/Forms/GridField/GridFieldGroupDeleteAction.php) – the unlink
//! action of the Members list of a group, only for the current admin while another admin group keeps them an
//! admin.
//!
//! canUnlink() needs the current user's groups: the members it allows are worked out by the creator.

use std::any::Any;
use std::rc::Rc;

use crate::json::Json;
use crate::view::render::Renderer;

use crate::orm::data_object::OrmError;
use crate::php_serialize::PhpValue;

use super::grid_field::{ActionMenuItem, GridActionContext, GridField, GridFieldComponent, GridRecord};
use super::grid_field_delete_action::GridFieldDeleteAction;

/// PHP class name (`SilverStripe\Security\GridFieldGroupDeleteAction`).
pub const CLASS: &str = "SilverStripe\\Security\\GridFieldGroupDeleteAction";

/// `GridFieldGroupDeleteAction`: the unlink action of a group's Members list.
pub struct GridFieldGroupDeleteAction {
    /// The GridFieldDeleteAction this class extends (with `removeRelation`).
    pub parent: GridFieldDeleteAction,
    /// `$groupID`: the group whose members are listed.
    pub group_id: i64,
    /// canUnlink(): the IDs of the members that can be unlinked
    pub unlinkable: Vec<i64>,
}

impl GridFieldGroupDeleteAction {
    /// `GridFieldGroupDeleteAction::__construct($groupID)` with the members `canUnlink()` allows.
    pub fn new(group_id: i64, unlinkable: Vec<i64>) -> GridFieldGroupDeleteAction {
        GridFieldGroupDeleteAction { parent: GridFieldDeleteAction::new(true), group_id, unlinkable }
    }

    /// canUnlink()
    fn can_unlink(&self, record: &Rc<dyn GridRecord>) -> bool {
        record.class_name() == crate::security::_MEMBER_CLASS && self.unlinkable.contains(&record.id())
    }
}

impl ActionMenuItem for GridFieldGroupDeleteAction {
    fn title(&self, gf: &GridField, record: &Rc<dyn GridRecord>, column: &str, r: &Renderer) -> String {
        self.parent.title(gf, record, column, r)
    }

    fn group(&self, gf: &GridField, record: &Rc<dyn GridRecord>, column: &str) -> Option<String> {
        if !self.can_unlink(record) {
            return None;
        }
        self.parent.group(gf, record, column)
    }

    fn extra_data(&self, gf: &GridField, record: &Rc<dyn GridRecord>, column: &str) -> Json {
        self.parent.extra_data(gf, record, column)
    }

    fn extra_data_with(&self, gf: &GridField, record: &Rc<dyn GridRecord>, column: &str, r: &Renderer) -> Json {
        self.parent.extra_data_with(gf, record, column, r)
    }

    fn url(&self, gf: &GridField, record: &Rc<dyn GridRecord>, column: &str) -> Option<String> {
        self.parent.url(gf, record, column)
    }
}

impl GridFieldComponent for GridFieldGroupDeleteAction {
    fn class(&self) -> &'static str {
        CLASS
    }

    fn is_column_provider(&self) -> bool {
        true
    }

    fn augment_columns(&self, gf: &GridField, columns: &mut Vec<String>) {
        self.parent.augment_columns(gf, columns)
    }

    fn columns_handled(&self, gf: &GridField) -> Vec<String> {
        self.parent.columns_handled(gf)
    }

    fn column_content(&self, gf: &GridField, record: &Rc<dyn GridRecord>, column: &str, r: &Renderer) -> Option<String> {
        if self.can_unlink(record) {
            return self.parent.column_content(gf, record, column, r);
        }
        None
    }

    fn column_attributes(&self, gf: &GridField, record: &Rc<dyn GridRecord>, column: &str) -> Vec<(String, String)> {
        self.parent.column_attributes(gf, record, column)
    }

    fn actions(&self, gf: &GridField) -> Vec<String> {
        self.parent.actions(gf)
    }

    /// handleAction(): `!$actionName == 'unlinkrelation'` is always false – a found record must be unlinkable
    fn handle_action(&self, gf: &GridField, action: &str, args: &PhpValue, data: &[(String, String)], ctx: &GridActionContext) -> Result<(), OrmError> {
        let id = args.get("RecordID").map(|v| v.to_int()).unwrap_or(0);
        let record = gf.list.by_id(id, ctx.renderer);
        if record.as_ref().is_none_or(|r| self.can_unlink(r)) {
            return self.parent.handle_action(gf, action, args, data, ctx);
        }
        Err(super::grid_field_delete_action::validation_error(&ctx.i18n.t(
            &format!("{CLASS}.UnlinkSelfFailure"),
            "Cannot remove yourself from this group, you will lose admin rights",
            &[],
        )))
    }

    fn action_menu_item(&self) -> Option<&dyn ActionMenuItem> {
        Some(self)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
