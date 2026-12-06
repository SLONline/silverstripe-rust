//! `SilverStripe\Security\PermissionRole` – the ORM side (config, onAfterDelete), getCMSFields()
//! and the permission checks of the edit form.

use crate::orm::data_list::DataList;
use crate::orm::data_object::{DataObject, DataObjectHooks, OrmError};
use crate::orm::data_object_schema::{ClassSpec, DATA_OBJECT};
use crate::orm::DataStore;
use crate::php_serialize::PhpValue;
use crate::security::permission_role_code;
use std::rc::Rc;
use super::permission_checkbox_set_field::{PermissionCheckboxSetField, RecordCodes};
use super::Member;
use crate::forms::checkbox_field::CheckboxField;
use crate::forms::field_list::FieldList;
use crate::forms::form_field::rc;
use crate::forms::tab::Tab;
use crate::forms::tab_set::TabSet;
use crate::forms::text_field::TextField;
use crate::view::dbfield::raw2xml;
use crate::view::Engine;

/// PHP class name `SilverStripe\Security\PermissionRole`.
pub const CLASS: &str = "SilverStripe\\Security\\PermissionRole";

/// ORM schema of PermissionRole.
pub static SPEC: ClassSpec = ClassSpec {
    class: CLASS,
    parent: DATA_OBJECT,
    table_name: Some("PermissionRole"),
    db: &[("Title", "Varchar"), ("OnlyAdminCanApply", "Boolean")],
    has_one: &[],
    has_many: &[("Codes", permission_role_code::CLASS)],
    defaults: &[],
    extensions: &[],
    cascade_deletes: &[],
    many_many: &[],
    belongs_many_many: &[("Groups", "SilverStripe\\Security\\Group")],
    many_many_through: &[],
};

/// A PermissionRole record (as the CMS edit form sees it); its ORM side is the DataObjectHooks
/// implementation, registered with `SINGLETON`
#[derive(Clone, Debug, Default)]
pub struct PermissionRole {
    /// Record ID.
    pub id: i64,
    /// `Title` field.
    pub title: Option<String>,
    /// `OnlyAdminCanApply` field.
    pub only_admin_can_apply: bool,
    /// `$this->Codes()` codes
    pub codes: Vec<String>,
}

/// singleton(PermissionRole): the DataObjectHooks instance registered with the ORM
pub static SINGLETON: PermissionRole = PermissionRole { id: 0, title: None, only_admin_can_apply: false, codes: Vec::new() };

impl DataObjectHooks for PermissionRole {
    fn default_sort_config(&self) -> Option<&'static str> {
        Some("\"Title\"")
    }

    /// PermissionRole::onAfterDelete(): delete the associated permission codes
    fn on_after_delete(&self, ds: &DataStore, obj: &mut DataObject) -> Result<(), OrmError> {
        let id = obj.get_field("ID").to_int();
        for mut code in DataList::create(permission_role_code::CLASS).filter("RoleID", PhpValue::Int(id)).to_vec(ds)? {
            code.delete(ds)?;
        }
        Ok(())
    }

    fn default_sort(&self) -> Option<&'static str> {
        Some("Title")
    }
}

// ---------------------------------------------------------------- getCMSFields() and the edit form record API



const PERMISSION_ROLE_CODE: &str = "SilverStripe\\Security\\PermissionRoleCode";


impl PermissionRole {
    /// A new role (`item/new`)
    pub fn new_record() -> PermissionRole {
        PermissionRole { id: 0, title: None, only_admin_can_apply: false, codes: vec![] }
    }

    /// `DataList::byID($id)`
    pub fn load(ds: &DataStore, id: i64) -> Option<PermissionRole> {
        let rows = ds.prepared("SELECT \"ID\", \"Title\", \"OnlyAdminCanApply\" FROM \"PermissionRole\" WHERE \"ID\" = ?", &[PhpValue::Int(id)]).ok()?;
        let r = rows.first()?;
        let get = |i: usize| r.get(i).map(|(_, v)| v.clone()).unwrap_or(PhpValue::Null);
        let codes = ds
            .prepared("SELECT \"Code\" FROM \"PermissionRoleCode\" WHERE \"RoleID\" = ? ORDER BY \"ID\"", &[PhpValue::Int(id)])
            .unwrap_or_default()
            .iter()
            .filter_map(|c| c.first().map(|(_, v)| v.to_php_string()))
            .collect();
        Some(PermissionRole {
            id: get(0).to_int(),
            title: Some(get(1)).filter(|v| !v.is_null()).map(|v| v.to_php_string()),
            only_admin_can_apply: get(2).to_int() != 0,
            codes,
        })
    }

    /// PermissionCheckboxSetField::Field() with the form record: the role's `Codes()`, each "assigned to" it
    fn record_codes(&self, e: &Engine) -> RecordCodes {
        let mut rc = RecordCodes::default();
        let title = raw2xml(self.title.as_deref().unwrap_or(""));
        for code in &self.codes {
            let msg = e.t("SilverStripe\\Security\\PermissionCheckboxSetField.AssignedTo", "assigned to \"{title}\"", &[("title", title.clone())]);
            match rc.uninherited.iter_mut().find(|(c, _)| c == code) {
                Some(entry) => entry.1.push(msg),
                None => rc.uninherited.push((code.clone(), vec![msg])),
            }
        }
        rc
    }

    /// PermissionRole::canView() / canCreate() / canEdit() / canDelete(): APPLY_ROLES
    fn can(member: Option<&Member>) -> bool {
        member.is_some_and(|m| m.check(&["APPLY_ROLES"]))
    }

    /// PermissionRole::getCMSFields() with the record's values (Form::loadDataFrom())
    pub fn cms_fields(&self, e: &Engine, ds: &DataStore, current: Option<&Member>) -> FieldList {
        let main = vec![
            // Varchar: maxLength 255
            rc(TextField::new(
                "Title",
                Some(PhpValue::Str(e.t(&format!("{CLASS}.Title"), "Title", &[]))),
                self.title.clone().map(PhpValue::Str).unwrap_or(PhpValue::Null),
                Some(255),
            )),
            rc(CheckboxField::new(
                "OnlyAdminCanApply",
                Some(PhpValue::Str(e.t(&format!("{CLASS}.OnlyAdminCanApply"), "Only admin can apply", &[]))),
                PhpValue::Bool(self.only_admin_can_apply),
            )),
        ];
        let fields = FieldList::new(vec![rc(TabSet::new(
            "Root",
            None,
            vec![rc(Tab::new("Main", Some(&e.t("SilverStripe\\Forms\\FormScaffolder.TABMAIN", "Main", &[])), main))],
        ))]);

        let current_is_admin = current.is_some_and(|c| c.has_permission(&["ADMIN"]));
        let mut permission_field = PermissionCheckboxSetField::new(
            e,
            ds,
            "Codes",
            Some(PhpValue::Str(e.t(&format!("{}.PLURALNAME", super::permission::CLASS), "Permissions", &[]))),
            PERMISSION_ROLE_CODE,
            "RoleID",
            None,
            current_is_admin,
        );
        // Field() adds the form's record
        permission_field.form_record = Some(Rc::new(self.record_codes(e)));
        // Permission.hidden_permissions
        permission_field.set_hidden_permissions(vec![]);
        let _ = fields.add_field_to_tab("Root.Main", rc(permission_field), None);
        fields
    }
}

impl crate::forms::grid_field::grid_field_detail_form_item_request::DetailRecord for PermissionRole {
    fn class_name(&self) -> &'static str {
        CLASS
    }
    fn load_by_id(&self, ds: &DataStore, id: i64) -> Option<Rc<dyn crate::forms::grid_field::grid_field_detail_form_item_request::DetailRecord>> {
        PermissionRole::load(ds, id).map(|r| Rc::new(r) as Rc<dyn crate::forms::grid_field::grid_field_detail_form_item_request::DetailRecord>)
    }
    fn id(&self) -> i64 {
        self.id
    }
    /// DataObject::getTitle(): the Title field
    fn title(&self) -> Option<String> {
        self.title.clone()
    }
    fn can_view(&self, member: Option<&Member>) -> bool {
        Self::can(member)
    }
    fn can_edit(&self, member: Option<&Member>) -> bool {
        Self::can(member)
    }
    fn can_delete(&self, member: Option<&Member>) -> bool {
        Self::can(member)
    }
    fn can_create(&self, member: Option<&Member>) -> bool {
        Self::can(member)
    }
    fn cms_fields(&self, e: &Engine, ds: &DataStore, current: Option<&Member>) -> FieldList {
        PermissionRole::cms_fields(self, e, ds, current)
    }
    /// PermissionRole.require_sudo_mode
    fn require_sudo_mode(&self) -> bool {
        true
    }
    fn singular_name(&self, e: &Engine) -> String {
        e.translate(&format!("{CLASS}.SINGULARNAME"), "Role")
    }
}
