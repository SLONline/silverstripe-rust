//! `SilverStripe\Security\Group` – the ORM side (config, setCode, validate, onBeforeWrite,
//! onBeforeDelete, dedupeCode), getCMSFields() and the record API of the GridField detail form.

use crate::core::convert;
use crate::forms::validation::{ValidationResult, TYPE_ERROR};
use crate::orm::data_list::DataList;
use crate::orm::data_object::{DataObject, DataObjectHooks, OrmError};
use crate::orm::data_object_schema::{ClassSpec, DATA_OBJECT};
use crate::orm::DataStore;
use crate::php_serialize::PhpValue;
use crate::security::permission::{self, Permission};
use std::rc::Rc;
use super::permission::privileged_permissions;
use super::permission_checkbox_set_field::{group_record_codes, PermissionCheckboxSetField};
use super::Member;
use crate::forms::dropdown_field::DropdownField;
use crate::forms::field_list::FieldList;
use crate::forms::form_field::{rc, FieldRc, FormFieldTrait};
use crate::forms::grid_field::grid_field::{ArrayRecord, GridFieldComponent, GridFieldList, GridModel, GridRecord};
use crate::forms::grid_field::grid_field_add_existing_autocompleter::GridFieldAddExistingAutocompleter;
use crate::forms::grid_field::grid_field_add_new_button::GridFieldAddNewButton;
use crate::forms::grid_field::grid_field_edit_button::GridFieldEditButton;
use crate::forms::grid_field::grid_field_export_button::GridFieldExportButton;
use crate::forms::grid_field::grid_field_group_delete_action::GridFieldGroupDeleteAction;
use crate::forms::grid_field::grid_field_print_button::GridFieldPrintButton;
use crate::forms::grid_field::grid_field_action_menu::GridFieldActionMenu;
use crate::forms::grid_field::grid_field_button_row::GridFieldButtonRow;
use crate::forms::grid_field::grid_field_data_columns::GridFieldDataColumns;
use crate::forms::grid_field::grid_field_detail_form::GridFieldDetailForm;
use crate::forms::grid_field::grid_field_filter_header::GridFieldFilterHeader;
use crate::forms::grid_field::grid_field_page_count::GridFieldPageCount;
use crate::forms::grid_field::grid_field_paginator::GridFieldPaginator;
use crate::forms::grid_field::grid_field_sortable_header::GridFieldSortableHeader;
use crate::forms::grid_field::grid_field_toolbar_header::GridFieldToolbarHeader;
use crate::forms::grid_field_form_field::GridFieldFormField;
use crate::forms::hidden_field::HiddenField;
use crate::forms::html_editor::html_editor_config;
use crate::forms::listbox_field::ListboxField;
use crate::forms::literal_field::LiteralField;
use crate::forms::tab::Tab;
use crate::forms::tab_set::TabSet;
use crate::forms::text_field::TextField;
use crate::forms::textarea_field::TextareaField;
use crate::php_serialize::Key;
use crate::view::value::Value;
use crate::view::Engine;

/// PHP class name `SilverStripe\Security\Group`.
pub const CLASS: &str = "SilverStripe\\Security\\Group";

/// ORM schema of Group (db fields, relations, indexes).
pub static SPEC: ClassSpec = ClassSpec {
    class: CLASS,
    parent: DATA_OBJECT,
    table_name: Some("Group"),
    db: &[
        ("Title", "Varchar(255)"),
        ("Description", "Text"),
        ("Code", "Varchar(255)"),
        ("Locked", "Boolean"),
        ("Sort", "Int"),
        ("HtmlEditorConfig", "Text"),
    ],
    has_one: &[("Parent", CLASS)],
    has_many: &[("Permissions", permission::CLASS), ("Groups", CLASS)],
    defaults: &[],
    // Hierarchy (Group.extensions) and InheritedPermissionFlusher (framework _config/extensions.yml,
    // onFlushCache)
    extensions: &[crate::orm::hierarchy::hierarchy::CLASS, super::inherited_permission_flusher::CLASS],
    cascade_deletes: &[],
    many_many: &[("Members", crate::security::MEMBER_CLASS), ("Roles", crate::security::permission_role_cms_fields::CLASS)],
    belongs_many_many: &[],
    many_many_through: &[],
};

/// A Group record (as the CMS edit form sees it); its ORM side is the DataObjectHooks
/// implementation, registered with `SINGLETON`
#[derive(Clone, Debug, Default)]
pub struct Group {
    /// Record ID.
    pub id: i64,
    /// `Title` field.
    pub title: Option<String>,
    /// `Description` field.
    pub description: Option<String>,
    /// `ParentID` field (0 = top level).
    pub parent_id: i64,
    /// the unsaved ParentID value after a save (`$record->ParentID` before it is read again)
    pub parent_id_value: Option<PhpValue>,
    /// `HtmlEditorConfig` field.
    pub html_editor_config: Option<String>,
    /// Group::grantsEscalatingPermissions() (read with the record)
    pub grants_escalating_permissions: bool,
}

/// singleton(Group): the DataObjectHooks instance registered with the ORM
pub static SINGLETON: Group = Group { id: 0, title: None, description: None, parent_id: 0, parent_id_value: None, html_editor_config: None, grants_escalating_permissions: false };

impl Group {
    /// Group::setCode()
    pub fn set_code(obj: &mut DataObject, val: &PhpValue) {
        obj.set_field("Code", PhpValue::Str(convert::raw2url(&val.to_php_string())));
    }

    /// Group::dedupeCode()
    fn dedupe_code(ds: &DataStore, obj: &mut DataObject) -> Result<(), OrmError> {
        let current = DataList::create(CLASS).exclude("ID", PhpValue::Int(obj.id())).map(ds, "Code", "Title")?;
        let base = obj.get_field("Code");
        let mut code = base.clone();
        let mut count = 2;
        while current.iter().any(|(k, _)| *k == code.to_php_string()) {
            code = PhpValue::Str(format!("{}-{count}", base.to_php_string()));
            count += 1;
        }
        obj.set_field("Code", code);
        Ok(())
    }

    /// The default administrators group (Group::requireDefaultRecords(),
    /// DefaultAdminService::findOrCreateAdminGroup())
    pub fn create_admin_group(ds: &DataStore) -> Result<DataObject, OrmError> {
        let mut admin_group = DataObject::create(ds, CLASS);
        admin_group.set(ds, "Code", PhpValue::str("administrators"));
        admin_group.set(ds, "Title", PhpValue::str("Administrators"));
        admin_group.set(ds, "Sort", PhpValue::Int(0));
        admin_group.write(ds)?;
        crate::security::permission::Permission::grant(ds, admin_group.id(), "ADMIN")?;
        Ok(admin_group)
    }

    /// Hierarchy::collateAncestorIDs() of a group (itself and its parents)
    fn collate_ancestor_ids(ds: &DataStore, group: &DataObject) -> Vec<i64> {
        let mut ids = vec![group.id()];
        let mut node = group.get_component(ds, "Parent").ok().flatten();
        while let Some(n) = node {
            if ids.contains(&n.id()) {
                break;
            }
            ids.push(n.id());
            node = n.get_component(ds, "Parent").ok().flatten();
        }
        ids
    }
}

impl DataObjectHooks for Group {
    /// Group::requireDefaultRecords(): the content authors group when there is no group, an
    /// administrators group when no group has ADMIN
    fn require_default_records(&self, ds: &DataStore, _class: &str) -> Result<(), OrmError> {
        // Add default author group if no other group exists
        if DataList::create(CLASS).count(ds)? == 0 {
            let mut author_group = DataObject::create(ds, CLASS);
            author_group.set(ds, "Code", PhpValue::str("content-authors"));
            author_group.set(ds, "Title", PhpValue::str("Content Authors"));
            author_group.set(ds, "Sort", PhpValue::Int(1));
            author_group.write(ds)?;
            for code in ["CMS_ACCESS_CMSMain", "CMS_ACCESS_AssetAdmin", "CMS_ACCESS_ReportAdmin", "SITETREE_REORGANISE"] {
                Permission::grant(ds, author_group.id(), code)?;
            }
        }
        // Add default admin group if none with permission code ADMIN exists
        if Permission::get_groups_by_permission(ds, "ADMIN").is_empty() {
            Group::create_admin_group(ds)?;
        }
        // Members are populated through Member->requireDefaultRecords()
        Ok(())
    }

    fn indexes(&self) -> &'static [(&'static str, crate::orm::data_object_schema::IndexConfig)] {
        use crate::orm::data_object_schema::IndexConfig;
        &[("Title", IndexConfig::True), ("Code", IndexConfig::True), ("Sort", IndexConfig::True)]
    }

    fn set_property(&self, _ds: &DataStore, obj: &mut DataObject, name: &str, value: &PhpValue) -> bool {
        if name.eq_ignore_ascii_case("Code") {
            Group::set_code(obj, value);
            return true;
        }
        false
    }

    /// Group::validate()
    fn validate(&self, ds: &DataStore, obj: &DataObject, result: &mut ValidationResult) {
        if let Ok(Some(parent)) = obj.get_component(ds, "Parent") {
            let is_admin = ds.viewer.as_ref().is_some_and(|m| m.check(&["ADMIN"]));
            if !is_admin {
                let ids = Group::collate_ancestor_ids(ds, &parent);
                if Permission::any_group_grants_permission(ds, &ids, &permission::privileged_permissions().iter().map(String::as_str).collect::<Vec<_>>()) {
                    result.add_error(
                        &format!(
                            "Can't assign parent group \"{}\" with privileged permissions (requires ADMIN access)",
                            parent.get_str("Title")
                        ),
                        TYPE_ERROR,
                    );
                }
            }
        }
        let current = DataList::create(CLASS)
            .filter("ID:not", PhpValue::Int(obj.id()))
            .map(ds, "Code", "Title")
            .unwrap_or_default();
        let title = obj.get_field("Title");
        if current.iter().any(|(_, t)| t.loose_eq(&title)) {
            result.add_error(
                &format!("A Group ({}) already exists with the same Title", title.to_php_string()),
                TYPE_ERROR,
            );
        }
    }

    /// Group::onBeforeWrite()
    fn on_before_write(&self, ds: &DataStore, obj: &mut DataObject) -> Result<(), OrmError> {
        let title = obj.get_field("Title");
        if !obj.get_field("Code").truthy() && !title.loose_eq(&PhpValue::Str("New Group".into())) {
            Group::set_code(obj, &title);
        }
        Group::dedupe_code(ds, obj)
    }

    /// Group::onBeforeDelete()
    fn on_before_delete(&self, ds: &DataStore, obj: &mut DataObject) -> Result<(), OrmError> {
        for mut group in obj.related(ds, "Groups")? {
            group.delete(ds)?;
        }
        for mut permission in obj.related(ds, "Permissions")? {
            permission.delete(ds)?;
        }
        Ok(())
    }
}

/// Group's Hierarchy as the source of a TreeDropdownField / TreeMultiselectField (`$sourceObject = Group::class`,
/// labels from Title). Group has no default_sort: the rows come in ID order.
pub struct GroupTreeSource<T: 'static> {
    /// the request object that holds the data store
    pub owner: std::rc::Rc<T>,
    /// Reads the data store from the owner.
    pub store: fn(&T) -> &DataStore,
    /// `_t('SilverStripe\Forms\DropdownField.SEARCH_OR_CHOOSE_MODEL', ...)` with Group's singular name
    pub search_or_choose: String,
}

impl<T: 'static> GroupTreeSource<T> {
    /// Builds the tree source; translates the "Search or choose" placeholder with Group's singular name.
    pub fn new(owner: std::rc::Rc<T>, store: fn(&T) -> &DataStore, t: &crate::view::i18n::Translator) -> GroupTreeSource<T> {
        let name = t.t(&format!("{CLASS}.SINGULARNAME"), "Group", &[]);
        let search_or_choose = t.t("SilverStripe\\Forms\\DropdownField.SEARCH_OR_CHOOSE_MODEL", "(Search or choose {name})", &[("name", name)]);
        GroupTreeSource { owner, store, search_or_choose }
    }

    fn nodes(&self, where_sql: &str, params: &[PhpValue]) -> Vec<crate::forms::tree_dropdown_field::TreeDropdownNode> {
        let sql = format!("SELECT \"ID\", \"ParentID\", \"ClassName\", \"Title\" FROM \"Group\"{where_sql} ORDER BY \"ID\"");
        (self.store)(&self.owner)
            .prepared(&sql, params)
            .unwrap_or_default()
            .iter()
            .map(|r| {
                let get = |i: usize| r.get(i).map(|(_, v)| v.clone()).unwrap_or(PhpValue::Null);
                let title = get(3);
                crate::forms::tree_dropdown_field::TreeDropdownNode {
                    id: get(0).to_int(),
                    parent_id: get(1).to_int(),
                    class_name: get(2).to_php_string(),
                    // Group::getTreeTitle(): the escaped Title
                    treetitle: PhpValue::Str(crate::view::dbfield::raw2xml(&title.to_php_string())),
                    title,
                }
            })
            .collect()
    }
}

impl<T: 'static> crate::forms::tree_dropdown_field::TreeDropdownSource for GroupTreeSource<T> {
    fn singleton(&self) -> crate::forms::tree_dropdown_field::TreeDropdownNode {
        crate::forms::tree_dropdown_field::TreeDropdownNode { id: 0, parent_id: 0, class_name: CLASS.into(), title: PhpValue::Null, treetitle: PhpValue::str("") }
    }
    fn node(&self, id: i64) -> Option<crate::forms::tree_dropdown_field::TreeDropdownNode> {
        self.nodes(" WHERE \"ID\" = ?", &[PhpValue::Int(id)]).into_iter().next()
    }
    fn children(&self, id: i64) -> Vec<crate::forms::tree_dropdown_field::TreeDropdownNode> {
        self.nodes(" WHERE \"ParentID\" = ?", &[PhpValue::Int(id)])
    }
    /// Hierarchy::numChildren() after TreeDropdownField::tree() → prepopulate_numchildren_cache(Group):
    /// the query is built from `singleton(Group)->stageChildren(true, true)`, but Group::stageChildren()
    /// ignores its parameters and filters on the singleton's ParentID = 0, so the complete cache only knows
    /// the root's children – every group except the root has 0 children (jstree-leaf), even though its children are rendered.
    fn num_children(&self, id: i64) -> usize {
        if id == 0 { self.children(0).len() } else { 0 }
    }
    fn search_results(&self, _label_field: &str, search: &str) -> Vec<crate::forms::tree_dropdown_field::TreeDropdownNode> {
        self.nodes(" WHERE \"Title\" LIKE ?", &[PhpValue::Str(format!("%{search}%"))])
    }
    fn by_ids(&self, ids: &[i64]) -> Vec<crate::forms::tree_dropdown_field::TreeDropdownNode> {
        if ids.is_empty() {
            return vec![];
        }
        let marks = vec!["?"; ids.len()].join(", ");
        let params: Vec<PhpValue> = ids.iter().map(|i| PhpValue::Int(*i)).collect();
        self.nodes(&format!(" WHERE \"ID\" IN ({marks})"), &params)
    }
    /// TreeDropdownField::getCacheKey(): `DataList::create(Group::class)->max('LastEdited')`
    fn cache_key(&self) -> PhpValue {
        (self.store)(&self.owner)
            .prepared("SELECT MAX(\"LastEdited\") FROM \"Group\"", &[])
            .ok()
            .and_then(|r| r.first().and_then(|r| r.first().map(|(_, v)| v.clone())))
            .unwrap_or(PhpValue::Null)
    }
    fn object_for_key(&self, _key_field: &str, _title_field: &str, _label_field: &str, key: &PhpValue) -> Option<crate::forms::tree_dropdown_field::TreeDropdownRecord> {
        let id = key.to_php_string().parse::<i64>().ok()?;
        let n = self.node(id)?;
        let mut ancestors = vec![n.title.to_php_string()];
        let mut parent = n.parent_id;
        while parent > 0 {
            let Some(p) = self.node(parent) else { break };
            ancestors.push(p.title.to_php_string());
            parent = p.parent_id;
        }
        ancestors.reverse();
        Some(crate::forms::tree_dropdown_field::TreeDropdownRecord { id: PhpValue::Int(n.id), title: n.title.clone(), treetitle: n.title, ancestor_titles: ancestors })
    }
    fn search_or_choose_model(&self) -> String {
        self.search_or_choose.clone()
    }
}

// ---------------------------------------------------------------- getCMSFields() and the edit form record API



const MEMBER_CLASS: &str = super::MEMBER_CLASS;
const SECURITY_ADMIN_ROLES_LINK: &str = "admin/security/roles";


fn rows(ds: &DataStore, sql: &str, params: &[PhpValue]) -> Vec<Vec<(String, PhpValue)>> {
    ds.prepared(sql, params).unwrap_or_default()
}

fn col(row: &[(String, PhpValue)], i: usize) -> PhpValue {
    row.get(i).map(|(_, v)| v.clone()).unwrap_or(PhpValue::Null)
}

fn opt_str(v: PhpValue) -> Option<String> {
    (!v.is_null()).then(|| v.to_php_string())
}

/// Group::get() in its default order: (ID, Title, ParentID)
fn all_groups(ds: &DataStore) -> Vec<(i64, String, i64)> {
    rows(ds, "SELECT \"ID\", \"Title\", \"ParentID\" FROM \"Group\" ORDER BY \"ID\"", &[])
        .iter()
        .map(|r| (col(r, 0).to_int(), col(r, 1).to_php_string(), col(r, 2).to_int()))
        .collect()
}

/// Hierarchy::getAncestors() of a group: parent first
fn ancestors(groups: &[(i64, String, i64)], id: i64) -> Vec<i64> {
    let mut out = vec![];
    let mut parent = groups.iter().find(|g| g.0 == id).map(|g| g.2).unwrap_or(0);
    while parent != 0 && parent != id && !out.contains(&parent) {
        out.push(parent);
        parent = groups.iter().find(|g| g.0 == parent).map(|g| g.2).unwrap_or(0);
    }
    out
}

/// `$group->Roles()` IDs (PermissionRole default_sort Title)
fn role_ids(ds: &DataStore, group_id: i64) -> Vec<i64> {
    rows(
        ds,
        "SELECT \"PermissionRole\".\"ID\" FROM \"PermissionRole\" INNER JOIN \"Group_Roles\" ON \"Group_Roles\".\"PermissionRoleID\" = \"PermissionRole\".\"ID\" WHERE \"Group_Roles\".\"GroupID\" = ? ORDER BY \"PermissionRole\".\"Title\"",
        &[PhpValue::Int(group_id)],
    )
    .iter()
    .map(|r| col(r, 0).to_int())
    .collect()
}

impl Group {
    /// A new group (`item/new`)
    pub fn new_record() -> Group {
        Group { id: 0, title: None, description: None, parent_id: 0, parent_id_value: None, html_editor_config: None, grants_escalating_permissions: false }
    }

    /// `DataList::byID($id)`
    pub fn load(ds: &DataStore, id: i64) -> Option<Group> {
        let r = rows(ds, "SELECT \"ID\", \"Title\", \"Description\", \"ParentID\", \"HtmlEditorConfig\" FROM \"Group\" WHERE \"ID\" = ?", &[PhpValue::Int(id)]);
        let r = r.first()?;
        let mut group = Group {
            id: col(r, 0).to_int(),
            title: opt_str(col(r, 1)),
            description: opt_str(col(r, 2)),
            parent_id: col(r, 3).to_int(),
            parent_id_value: None,
            html_editor_config: opt_str(col(r, 4)),
            grants_escalating_permissions: false,
        };
        group.grants_escalating_permissions = group.grants_escalating(ds);
        Some(group)
    }

    /// Hierarchy::getBreadcrumbs($separator) of a group
    fn breadcrumbs(groups: &[(i64, String, i64)], id: i64, separator: &str) -> String {
        let mut crumbs: Vec<String> = ancestors(groups, id).iter().rev().filter_map(|a| groups.iter().find(|g| g.0 == *a).map(|g| g.1.clone())).collect();
        crumbs.push(groups.iter().find(|g| g.0 == id).map(|g| g.1.clone()).unwrap_or_default());
        crumbs.join(separator)
    }

    /// Group::getDecodedBreadcrumbs(): the other groups as ID → breadcrumbs
    fn decoded_breadcrumbs(&self, groups: &[(i64, String, i64)]) -> PhpValue {
        PhpValue::Array(
            groups
                .iter()
                .filter(|g| g.0 != self.id)
                .map(|g| (Key::Int(g.0), PhpValue::Str(Self::breadcrumbs(groups, g.0, " » "))))
                .collect(),
        )
    }

    /// Group::grantsEscalatingPermissions()
    fn grants_escalating(&self, ds: &DataStore) -> bool {
        if self.id == 0 {
            return false;
        }
        // EDIT_PERMISSIONS is privileged but cannot reach ADMIN
        let privileged = privileged_permissions();
        let escalating: Vec<&str> = privileged.iter().map(String::as_str).filter(|c| *c != "EDIT_PERMISSIONS").collect();
        // collateAncestorIDs(): this group and its ancestors
        let mut ids = vec![self.id];
        ids.extend(ancestors(&all_groups(ds), self.id));
        Permission::any_group_grants_permission(ds, &ids, &escalating)
    }

    /// Group::canView()
    pub fn can_view(&self, member: Option<&Member>) -> bool {
        let Some(m) = member else { return false };
        // user needs access to CMS_ACCESS_SecurityAdmin
        if m.check(&["CMS_ACCESS_SecurityAdmin"]) {
            return true;
        }
        // if user can grant access for specific groups, they need to be able to see the groups
        m.check(&["SITETREE_GRANT_ACCESS"])
    }

    /// Group::canEdit()
    pub fn can_edit(&self, member: Option<&Member>) -> bool {
        let Some(m) = member else { return false };
        // either we have an ADMIN or a privileged CMS user and a group that does not grant a permission
        // leading to ADMIN
        m.has_permission(&["ADMIN"]) || (m.check(&["CMS_ACCESS_SecurityAdmin"]) && !self.grants_escalating_permissions)
    }

    /// GridFieldGroupDeleteAction::canUnlink(): the current admin, unless this group is their only admin group
    /// (`$record->Groups()`: Member_GroupSet with the parent groups)
    fn unlinkable_members(&self, ds: &DataStore, current: Option<&Member>) -> Vec<i64> {
        let Some(m) = current else { return vec![] };
        if !m.has_permission(&["ADMIN"]) {
            return vec![];
        }
        let admin_groups = Permission::get_groups_by_permission(ds, "ADMIN");
        let groups: Vec<i64> = m.group_ids.iter().copied().filter(|g| admin_groups.contains(g)).collect();
        if groups.len() == 1 && groups.contains(&self.id) {
            return vec![];
        }
        vec![m.id]
    }

    /// The Members GridField: `GridField::create('Members', false, $this->DirectMembers(), $config)`
    fn members_grid_field(&self, e: &Engine, ds: &DataStore, current: Option<&Member>) -> FieldRc {
        // `$this->DirectMembers()`: the ManyManyList of Members (default sort Surname, FirstName); an unsaved
        // group has an UnsavedRelationList
        let list = match self.id {
            0 => GridFieldList::ArrayList(vec![]),
            id => {
                let members = crate::orm::many_many_list::ManyManyList::new(MEMBER_CLASS, "Group_Members", "MemberID", "GroupID", vec![]).for_foreign_id(id);
                GridFieldList::data_list(members.list(), |_ds, o, _r| {
                    let s = |k: &str| opt_str(o.get_field(k)).map(Value::varchar).unwrap_or(Value::Null);
                    let fields = vec![("FirstName".to_string(), s("FirstName")), ("Surname".to_string(), s("Surname")), ("Email".to_string(), s("Email"))];
                    Rc::new(ArrayRecord::new(o.id(), o.class(), fields)) as Rc<dyn GridRecord>
                })
            }
        };
        let names: Vec<String> = ["FirstName", "Surname", "Email"].iter().map(|s| s.to_string()).collect();
        let model = GridModel {
            class: MEMBER_CLASS.to_string(),
            plural_name: e.translate(&format!("{MEMBER_CLASS}.PLURALNAME"), "Members"),
            summary_fields: vec![
                ("FirstName".into(), e.translate(&format!("{MEMBER_CLASS}.FIRSTNAME"), "First Name")),
                ("Surname".into(), e.translate(&format!("{MEMBER_CLASS}.SURNAME"), "Surname")),
                ("Email".into(), e.translate(&format!("{MEMBER_CLASS}.EMAIL"), "Email")),
            ],
            searchable_fields: names.clone(),
            sortable: names.clone(),
            filterable: names,
            general_search_field: "q".into(),
            // Member.require_sudo_mode
            require_sudo_mode: true,
            search_fields: vec![],
        };
        // GridFieldConfig_RelationEditor + a button row after with export and print, GridFieldGroupDeleteAction
        // instead of GridFieldDeleteAction(true)
        let mut autocompleter = GridFieldAddExistingAutocompleter::new("buttons-before-right");
        autocompleter.search_fields = vec!["FirstName".into(), "Surname".into(), "Email".into()];
        autocompleter.results_format = "$Title ($Email)".into();
        let can_create_member = current.is_some_and(|m| m.has_permission(&["ADMIN"]));
        let components: Vec<Rc<dyn GridFieldComponent>> = vec![
            Rc::new(GridFieldButtonRow::new("before")),
            Rc::new(GridFieldAddNewButton::new("buttons-before-left", can_create_member, &e.translate(&format!("{MEMBER_CLASS}.SINGULARNAME"), "Member"))),
            Rc::new(autocompleter),
            Rc::new(GridFieldToolbarHeader),
            Rc::new(GridFieldSortableHeader::default()),
            Rc::new(GridFieldFilterHeader::default()),
            Rc::new(GridFieldDataColumns::default()),
            Rc::new(GridFieldEditButton::default()),
            Rc::new(GridFieldActionMenu),
            Rc::new(GridFieldGroupDeleteAction::new(self.id, self.unlinkable_members(ds, current))),
            Rc::new(GridFieldPageCount::new("toolbar-header-right")),
            Rc::new(GridFieldPaginator::new(None)),
            Rc::new(GridFieldDetailForm::default()),
            Rc::new(GridFieldButtonRow::new("after")),
            Rc::new(GridFieldExportButton::new("buttons-after-left")),
            Rc::new(GridFieldPrintButton::new("buttons-after-left")),
        ];
        let mut gf = GridFieldFormField::new("Members", Some(PhpValue::Bool(false)), model, list, components);
        // the list is in the item edit form of the groups list
        gf.state_level = 1;
        gf.list_source = Some(crate::forms::grid_field::grid_field::GridList::ManyMany {
            parent_class: CLASS.to_string(),
            parent_id: self.id,
            relation: "Members".into(),
        });
        gf.form_field.add_extra_class("members_grid");
        rc(gf)
    }

    /// Group::getCMSFields() with the record's values (Form::loadDataFrom())
    pub fn cms_fields(&self, e: &Engine, ds: &DataStore, current: Option<&Member>) -> FieldList {
        let groups = all_groups(ds);
        let label = |key: &str, default: &str| Some(PhpValue::Str(e.t(&format!("{CLASS}.{key}"), default, &[])));

        // TextField::create("Title", …): no maxlength
        let title = rc(TextField::new("Title", label("GROUPNAME", "Group name"), self.title.clone().map(PhpValue::Str).unwrap_or(PhpValue::Null), None));
        let mut parent = DropdownField::new("ParentID", label("Parent", "Parent Group"), self.decoded_breadcrumbs(&groups), match &self.parent_id_value {
            Some(v) => v.clone(),
            // a new record's ParentID 0 is not loaded (MERGE_IGNORE_FALSEISH)
            None if self.id == 0 && self.parent_id == 0 => PhpValue::Null,
            None => PhpValue::Int(self.parent_id),
        });
        parent.single_select_field.set_empty_string(" ");
        parent.base_mut().description = Some(e.t(&format!("{CLASS}.GroupReminder"), "If you choose a parent group, this group will take all it's roles", &[]));
        let description = rc(TextareaField::new("Description", label("Description", "Description"), self.description.clone().map(PhpValue::Str).unwrap_or(PhpValue::Null)));

        // PermissionCheckboxSetField('Permissions', false, Permission::class, 'GroupID', $this)
        let records = Rc::new(group_record_codes(e, ds, &[self.id], "Permissions"));
        let current_is_admin = current.is_some_and(|c| c.has_permission(&["ADMIN"]));
        let permissions = PermissionCheckboxSetField::new(e, ds, "Permissions", Some(PhpValue::Bool(false)), super::permission::CLASS, "GroupID", Some((records, 1)), current_is_admin);

        let fields = FieldList::new(vec![rc(TabSet::new(
            "Root",
            None,
            vec![
                rc(Tab::new("Members", Some(&e.t(&format!("{CLASS}.MEMBERS"), "Members", &[])), vec![title, rc(parent), description])),
                rc(Tab::new("Permissions", Some(&e.t(&format!("{CLASS}.PERMISSIONS"), "Permissions", &[])), vec![rc(permissions)])),
            ],
        ))]);

        if self.id != 0 {
            let _ = fields.add_field_to_tab("Root.Members", self.members_grid_field(e, ds, current), None);
        }

        // Only add a dropdown for HTML editor configurations if more than one is available.
        // Otherwise Member->getHtmlEditorConfigForCMS() will default to the 'cms' configuration.
        let editor_config_map = html_editor_config::get_available_configs_map();
        if editor_config_map.len() > 1 {
            let source = PhpValue::Array(editor_config_map.into_iter().map(|(k, v)| (Key::Str(k), v)).collect());
            let value = self.html_editor_config.clone().map(PhpValue::Str).unwrap_or(PhpValue::Null);
            let _ = fields.add_field_to_tab("Root.Permissions", rc(DropdownField::new("HtmlEditorConfig", Some(PhpValue::str("HTML Editor Configuration")), source, value)), Some("Permissions"));
        }

        if !current.is_some_and(|c| c.check(&["EDIT_PERMISSIONS"])) {
            fields.remove_field_from_tab("Root", "Permissions");
        }

        // Only show the "Roles" tab if permissions are granted to edit them,
        // and at least one role exists
        let mut all_roles: Vec<(i64, String, bool)> = rows(ds, "SELECT \"ID\", \"Title\", \"OnlyAdminCanApply\" FROM \"PermissionRole\" ORDER BY \"Title\"", &[])
            .iter()
            .map(|r| (col(r, 0).to_int(), col(r, 1).to_php_string(), col(r, 2).to_int() != 0))
            .collect();
        if current.is_some_and(|c| c.check(&["APPLY_ROLES"])) && !all_roles.is_empty() {
            let _ = fields.find_or_make_tab("Root.Roles", Some(&e.t(&format!("{CLASS}.ROLES"), "Roles", &[])));
            let intro = format!(
                "<p>{}<br /><a href=\"{}\" class=\"add-role\">{}</a></p>",
                e.t(
                    &format!("{CLASS}.ROLESDESCRIPTION"),
                    "Roles are predefined sets of permissions, and can be assigned to groups.<br />They are inherited from parent groups if required.",
                    &[]
                ),
                SECURITY_ADMIN_ROLES_LINK,
                e.t(&format!("{CLASS}.RolesAddEditLink"), "Manage roles", &[]),
            );
            let _ = fields.add_field_to_tab("Root.Roles", rc(LiteralField::new("", &intro)), None);

            // Add roles (and disable all checkboxes for inherited roles)
            if !current_is_admin {
                all_roles.retain(|r| !r.2);
            }
            let (group_role_ids, inherited_role_ids): (Vec<i64>, Vec<i64>) = if self.id != 0 {
                let group_roles = role_ids(ds, self.id);
                let mut inherited: Vec<i64> = vec![];
                for ancestor in ancestors(&groups, self.id) {
                    // ArrayList::merge()
                    inherited.extend(role_ids(ds, ancestor));
                }
                // `$groupRoles->column('ID') + $inheritedRoles->column('ID')`: the array union by key
                let mut union = group_roles.clone();
                union.extend(inherited.iter().skip(group_roles.len()));
                (union, inherited)
            } else {
                (vec![], vec![])
            };
            let ids = |v: &[i64]| PhpValue::Array(v.iter().enumerate().map(|(i, id)| (Key::Int(i as i64), PhpValue::Int(*id))).collect());
            let source = PhpValue::Array(all_roles.iter().map(|(id, t, _)| (Key::Int(*id), PhpValue::Str(t.clone()))).collect());
            // Form::loadDataFrom(): the group's Roles()
            let mut roles_field = ListboxField::new("Roles", Some(PhpValue::Bool(false)), source, ids(&role_ids(ds, self.id)), PhpValue::Null);
            roles_field.multi_select_field.set_default_items(ids(&group_role_ids));
            roles_field.base_mut().set_attribute("data-placeholder", PhpValue::Str(e.t(&format!("{CLASS}.AddRole"), "Add a role for this group", &[])));
            roles_field.set_disabled_items(ids(&inherited_role_ids));
            if all_roles.is_empty() {
                roles_field.base_mut().set_attribute("data-placeholder", PhpValue::Str(e.t(&format!("{CLASS}.NoRoles"), "No roles found", &[])));
            }
            let _ = fields.add_field_to_tab("Root.Roles", rc(roles_field), None);
        }

        // loadDataFrom($record, MERGE_IGNORE_FALSEISH) of a new record: the ID 0 is not loaded
        fields.push(rc(HiddenField::new("ID", None, if self.id == 0 { PhpValue::Null } else { PhpValue::Int(self.id) })));
        fields
    }
}

impl crate::forms::grid_field::grid_field_detail_form_item_request::DetailRecord for Group {
    fn class_name(&self) -> &'static str {
        CLASS
    }
    /// the in-memory ParentID the form saved (the posted string)
    fn saved(&self, ds: &DataStore, obj: &crate::orm::data_object::DataObject) -> Option<Rc<dyn crate::forms::grid_field::grid_field_detail_form_item_request::DetailRecord>> {
        let mut record = Group::load(ds, obj.id())?;
        record.parent_id_value = Some(obj.get_field("ParentID"));
        Some(Rc::new(record))
    }
    fn load_by_id(&self, ds: &DataStore, id: i64) -> Option<Rc<dyn crate::forms::grid_field::grid_field_detail_form_item_request::DetailRecord>> {
        Group::load(ds, id).map(|r| Rc::new(r) as Rc<dyn crate::forms::grid_field::grid_field_detail_form_item_request::DetailRecord>)
    }
    fn id(&self) -> i64 {
        self.id
    }
    /// DataObject::getTitle(): the Title field
    fn title(&self) -> Option<String> {
        self.title.clone()
    }
    fn can_view(&self, member: Option<&Member>) -> bool {
        Group::can_view(self, member)
    }
    fn can_edit(&self, member: Option<&Member>) -> bool {
        Group::can_edit(self, member)
    }
    /// Group::canDelete(): canEdit()
    fn can_delete(&self, member: Option<&Member>) -> bool {
        self.can_edit(member)
    }
    /// DataObject::canCreate(): ADMIN
    fn can_create(&self, member: Option<&Member>) -> bool {
        member.is_some_and(|m| m.has_permission(&["ADMIN"]))
    }
    fn cms_fields(&self, e: &Engine, ds: &DataStore, current: Option<&Member>) -> FieldList {
        Group::cms_fields(self, e, ds, current)
    }
    /// Group.require_sudo_mode
    fn require_sudo_mode(&self) -> bool {
        true
    }
    /// Group::getCMSCompositeValidator(): the required Title
    fn cms_composite_validator(&self, _ds: &DataStore) -> Box<dyn crate::forms::validation::validator::Validator> {
        Box::new(crate::forms::validation::composite_validator::CompositeValidator::new(vec![Box::new(
            crate::forms::validation::required_fields_validator::RequiredFieldsValidator::new(&["Title"]),
        )]))
    }
    fn singular_name(&self, e: &Engine) -> String {
        e.translate(&format!("{CLASS}.SINGULARNAME"), "Group")
    }
}

/// Group::collateFamilyIDs(): the group and all its descendants, level by level
pub fn collate_family_ids(ds: &DataStore, id: i64) -> Vec<i64> {
    let mut family_ids: Vec<i64> = vec![];
    let mut chunk_to_add = vec![id];
    while !chunk_to_add.is_empty() {
        family_ids.extend(chunk_to_add.iter().copied());
        // Get the children of *all* the groups identified in the previous chunk.
        let params: Vec<PhpValue> = chunk_to_add.iter().map(|i| PhpValue::Int(*i)).collect();
        let sql = format!("SELECT \"Group\".\"ID\" FROM \"Group\" WHERE (\"Group\".\"ParentID\" IN ({}))", vec!["?"; params.len()].join(", "));
        chunk_to_add = ds.prepared(&sql, &params).unwrap_or_default().iter().filter_map(|r| r.first().map(|(_, v)| v.to_int())).collect();
    }
    family_ids
}
