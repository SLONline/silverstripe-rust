//! `SilverStripe\Admin\SecurityAdmin` (admin/code/SecurityAdmin.php) – users, groups and roles.

use framework::search::search_context::{SearchFieldKind, SearchFieldSpec};
use framework::forms::grid_field::grid_field_detail_form_item_request::DetailRecord;
use framework::security::group_cms_fields::GroupRecord;
use framework::security::member_cms_fields::MemberRecord;
use framework::security::permission_role_cms_fields::PermissionRoleRecord;
use std::rc::Rc;

use framework::forms::grid_field::grid_field::{ArrayRecord, GridModel, GridRecord};
use framework::orm::{get_i64, get_str};
use framework::view::render::Renderer;
use framework::view::value::Value;
use sea_query::{Alias, Order, Query};

use crate::admin_controller::{AdminClass, ManagedModel, RequiredPermissionCodes};
use crate::left_and_main::LeftAndMain;
use crate::model_admin::MODEL_ADMIN;

/// The PHP class name of SecurityAdmin.
pub const SECURITY_ADMIN: &str = "SilverStripe\\Admin\\SecurityAdmin";

/// The admin class (CMS section) definition.
pub static CLASS: AdminClass = AdminClass {
    class: SECURITY_ADMIN,
    parent: MODEL_ADMIN,
    url_segment: Some("security"),
    url_rule: "/$ModelClass/$Action",
    menu_title: Some("Security"),
    menu_priority: 0.0,
    menu_icon_class: Some("font-icon-torsos-all"),
    model_class: Some("SilverStripe\\Security\\Group"),
    required_permission_codes: RequiredPermissionCodes::Codes(&["CMS_ACCESS_SecurityAdmin"]),
    allowed_actions: &["ImportForm"],
    managed_models: &MANAGED_MODELS,
    model_list: Some(model_list),
    ..AdminClass::BASE
};

/// SecurityAdmin.managed_models (titles as getManagedModels() sets them)
pub static MANAGED_MODELS: [ManagedModel; 3] = [
    ManagedModel { tab: "users", data_class: MEMBER, title: ("SilverStripe\\Admin\\SecurityAdmin.Users", "Users") },
    ManagedModel { tab: "groups", data_class: GROUP, title: ("SilverStripe\\Security\\Group.PLURALNAME", "Groups") },
    ManagedModel { tab: "roles", data_class: PERMISSION_ROLE, title: ("SilverStripe\\Security\\PermissionRole.PLURALNAME", "Roles") },
];

/// The PHP class name of Member.
pub const MEMBER: &str = "SilverStripe\\Security\\Member";
/// The PHP class name of Group.
pub const GROUP: &str = "SilverStripe\\Security\\Group";
/// The PHP class name of PermissionRole.
pub const PERMISSION_ROLE: &str = "SilverStripe\\Security\\PermissionRole";

/// SearchContext::getSearchFields() of the security models: TextFields (Varchar size as maxlength, none for
/// Text) titled like summary_fields
fn summary_search_fields(class: &str, summary: &[(String, String)]) -> Vec<SearchFieldSpec> {
    summary
        .iter()
        .map(|(name, title)| {
            let max_length = match (class, name.as_str()) {
                (MEMBER, "Email") => Some(254),
                (GROUP, "Description") => None,
                _ => Some(255),
            };
            SearchFieldSpec::new(name, title, SearchFieldKind::Text { max_length })
        })
        .collect()
}

/// DataObject::get($class) of the security models with their summary_fields / searchable_fields
fn model_list(lam: &Rc<LeftAndMain>, class: &str, r: &Renderer) -> Option<(GridModel, Vec<Rc<dyn GridRecord>>)> {
    let e = r.engine;
    let (table, columns, order, plural, summary): (&str, &[&str], &[&str], String, Vec<(String, String)>) = match class {
        MEMBER => (
            "Member",
            &["FirstName", "Surname", "Email"],
            &["Surname", "FirstName"],
            e.translate("SilverStripe\\Security\\Member.PLURALNAME", "Members"),
            vec![
                ("FirstName".into(), e.translate("SilverStripe\\Security\\Member.FIRSTNAME", "First Name")),
                ("Surname".into(), e.translate("SilverStripe\\Security\\Member.SURNAME", "Surname")),
                ("Email".into(), e.translate("SilverStripe\\Security\\Member.EMAIL", "Email")),
            ],
        ),
        GROUP => (
            "Group",
            &["Title", "Description"],
            &[],
            e.translate("SilverStripe\\Security\\Group.PLURALNAME", "Groups"),
            vec![
                ("Title".into(), e.translate("SilverStripe\\Security\\Group.GROUPNAME", "Group name")),
                ("Description".into(), e.translate("SilverStripe\\Security\\Group.Description", "Description")),
            ],
        ),
        PERMISSION_ROLE => (
            "PermissionRole",
            &["Title"],
            &["Title"],
            e.translate("SilverStripe\\Security\\PermissionRole.PLURALNAME", "Roles"),
            vec![("Title".into(), e.translate("SilverStripe\\Security\\PermissionRole.db_Title", "Title"))],
        ),
        _ => return None,
    };
    let mut q = Query::select();
    q.column(Alias::new("ID")).columns(columns.iter().map(|c| Alias::new(*c))).from(Alias::new(table));
    for o in order {
        q.order_by(Alias::new(*o), Order::Asc);
    }
    q.order_by(Alias::new("ID"), Order::Asc);
    let list: Vec<Rc<dyn GridRecord>> = lam
        .st
        .store
        .rows(&q)
        .iter()
        .map(|row| {
            let fields = columns.iter().map(|c| (c.to_string(), get_str(row, c).map(Value::varchar).unwrap_or(Value::Null))).collect();
            let id = get_i64(row, "ID");
            let mut rec = ArrayRecord::new(id, class, fields);
            // canEdit() / canDelete() of the record for the action buttons
            let current = lam.st.member.as_deref();
            let record: Option<Box<dyn DetailRecord>> = match class {
                MEMBER => MemberRecord::load(&lam.st.store, id).map(|m| Box::new(m) as Box<dyn DetailRecord>),
                GROUP => GroupRecord::load(&lam.st.store, id).map(|g| Box::new(g) as Box<dyn DetailRecord>),
                _ => PermissionRoleRecord::load(&lam.st.store, id).map(|g| Box::new(g) as Box<dyn DetailRecord>),
            };
            if let Some(record) = record {
                rec.can_edit = record.can_edit(current);
                rec.can_delete = record.can_delete(current);
            }
            Rc::new(rec) as Rc<dyn GridRecord>
        })
        .collect();
    let names: Vec<String> = columns.iter().map(|c| c.to_string()).collect();
    let model = GridModel {
        class: class.to_string(),
        plural_name: plural,
        summary_fields: summary.clone(),
        searchable_fields: names.clone(),
        sortable: names.clone(),
        filterable: names,
        general_search_field: "q".into(),
        require_sudo_mode: true,
        // searchableFields() → DBVarchar / DBText::scaffoldSearchField(): TextField with the column size
        search_fields: summary_search_fields(class, &summary),
    };
    Some((model, list))
}

/// SecurityAdmin::providePermissions()
pub fn provide_permissions(e: &framework::view::Engine) -> Vec<framework::security::permission::PermissionDef> {
    use framework::security::permission::PermissionDef;
    const P: &str = "SilverStripe\\Security\\Permission";
    let roles = e.t(&format!("{P}.PERMISSIONS_CATEGORY"), "Roles and access permissions", &[]);
    vec![
        crate::left_and_main::section_permission(
            e,
            &CLASS,
            "CMS_ACCESS_SecurityAdmin",
            Some(e.t(&format!("{SECURITY_ADMIN}.ACCESS_HELP"), "Allow viewing, adding and editing users, as well as assigning permissions and roles to them.", &[])),
            0,
        ),
        PermissionDef::new(
            "EDIT_PERMISSIONS",
            e.t(&format!("{SECURITY_ADMIN}.EDITPERMISSIONS"), "Manage permissions for groups", &[]),
            roles.clone(),
            Some(e.t(
                &format!("{SECURITY_ADMIN}.EDITPERMISSIONS_HELP"),
                "Ability to edit Permissions and IP Addresses for a group. Requires the \"Access to 'Security' section\" permission.",
                &[],
            )),
            0,
        ),
        PermissionDef::new(
            "APPLY_ROLES",
            e.t(&format!("{SECURITY_ADMIN}.APPLY_ROLES"), "Apply roles to groups", &[]),
            roles,
            Some(e.t(
                &format!("{SECURITY_ADMIN}.APPLY_ROLES_HELP"),
                "Ability to edit the roles assigned to a group. Requires the \"Access to 'Users' section\" permission.",
                &[],
            )),
            0,
        ),
    ]
}
