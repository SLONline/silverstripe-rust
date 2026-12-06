//! `SilverStripe\Admin\SecurityAdmin` (admin/code/SecurityAdmin.php) – users, groups and roles.

use framework::search::search_context::{SearchFieldKind, SearchFieldSpec};
use framework::forms::grid_field::grid_field_detail_form_item_request::DetailRecord;
use framework::security::group_cms_fields::GroupRecord;
use framework::security::member_cms_fields::MemberRecord;
use framework::security::permission_role_cms_fields::PermissionRoleRecord;
use std::any::Any;
use std::cell::OnceCell;
use std::rc::Rc;

use framework::forms::grid_field::grid_field::{GridFieldList, GridModel, GridRecord};
use framework::orm::data_list::DataList;
use framework::orm::data_object::DataObject;
use framework::orm::data_object_view::db_value;
use framework::orm::DataStore;
use framework::security::Member;
use framework::view::render::Renderer;
use framework::view::value::Value;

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

/// A Member, Group or PermissionRole of the GridField list: the DataObject of the DataList, with canView(),
/// canEdit() and canDelete() of the current member. Like PHP's permission checks, they read the record
/// itself (its groups, its escalating permissions) only when the current member's permissions do not decide.
struct SecurityRecord {
    object: DataObject,
    current: Option<Rc<Member>>,
    full: OnceCell<Option<Box<dyn DetailRecord>>>,
}

impl SecurityRecord {
    /// the record as the CMS fields load it (`DataList::byID()`), read once
    fn full(&self) -> Option<&dyn DetailRecord> {
        self.full
            .get_or_init(|| {
                DataStore::with_current(|ds| {
                    let id = self.object.id();
                    match self.object.class() {
                        MEMBER => MemberRecord::load(ds, id).map(|m| Box::new(m) as Box<dyn DetailRecord>),
                        GROUP => GroupRecord::load(ds, id).map(|g| Box::new(g) as Box<dyn DetailRecord>),
                        _ => PermissionRoleRecord::load(ds, id).map(|g| Box::new(g) as Box<dyn DetailRecord>),
                    }
                })
                .flatten()
            })
            .as_deref()
    }

    fn is_admin(&self) -> bool {
        self.current.as_deref().is_some_and(|m| m.has_permission(&["ADMIN"]))
    }
}

impl GridRecord for SecurityRecord {
    fn id(&self) -> i64 {
        self.object.id()
    }

    fn class_name(&self) -> String {
        self.object.class().to_string()
    }

    /// `$record->relField($fieldName)`: the database field cast by its spec
    fn field(&self, name: &str) -> Value {
        self.object.db_object(name).map(|f| db_value(&f)).unwrap_or(Value::Null)
    }

    /// Member::canView() (own record, CMS_ACCESS_SecurityAdmin), Group::canView(), PermissionRole::canView()
    fn can_view(&self) -> bool {
        let Some(m) = self.current.as_deref() else { return false };
        match self.object.class() {
            MEMBER => self.object.id() == m.id || m.check(&["CMS_ACCESS_SecurityAdmin"]),
            GROUP => m.check(&["CMS_ACCESS_SecurityAdmin"]) || m.check(&["SITETREE_GRANT_ACCESS"]),
            _ => self.full().is_some_and(|r| r.can_view(Some(m))),
        }
    }

    fn can_edit(&self) -> bool {
        let Some(m) = self.current.as_deref() else { return false };
        // Member::canEdit() / Group::canEdit(): an ADMIN edits any record
        if self.object.class() != PERMISSION_ROLE && (self.is_admin() || (self.object.class() == MEMBER && self.object.id() == m.id)) {
            return true;
        }
        self.full().is_some_and(|r| r.can_edit(Some(m)))
    }

    fn can_delete(&self) -> bool {
        let Some(m) = self.current.as_deref() else { return false };
        match self.object.class() {
            // Members are not allowed to remove themselves; an ADMIN deletes the others
            MEMBER if self.object.id() == m.id => false,
            MEMBER | GROUP if self.is_admin() => true,
            _ => self.full().is_some_and(|r| r.can_delete(Some(m))),
        }
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// ModelAdmin::getList(): `DataObject::singleton($this->modelClass)->get()` of the security models (their
/// default_sort), with their summary_fields / searchable_fields
fn model_list(lam: &Rc<LeftAndMain>, class: &str, r: &Renderer) -> Option<(GridModel, GridFieldList)> {
    let e = r.engine;
    let (columns, plural, summary): (&[&str], String, Vec<(String, String)>) = match class {
        MEMBER => (
            &["FirstName", "Surname", "Email"],
            e.translate("SilverStripe\\Security\\Member.PLURALNAME", "Members"),
            vec![
                ("FirstName".into(), e.translate("SilverStripe\\Security\\Member.FIRSTNAME", "First Name")),
                ("Surname".into(), e.translate("SilverStripe\\Security\\Member.SURNAME", "Surname")),
                ("Email".into(), e.translate("SilverStripe\\Security\\Member.EMAIL", "Email")),
            ],
        ),
        GROUP => (
            &["Title", "Description"],
            e.translate("SilverStripe\\Security\\Group.PLURALNAME", "Groups"),
            vec![
                ("Title".into(), e.translate("SilverStripe\\Security\\Group.GROUPNAME", "Group name")),
                ("Description".into(), e.translate("SilverStripe\\Security\\Group.Description", "Description")),
            ],
        ),
        PERMISSION_ROLE => (
            &["Title"],
            e.translate("SilverStripe\\Security\\PermissionRole.PLURALNAME", "Roles"),
            vec![("Title".into(), e.translate("SilverStripe\\Security\\PermissionRole.db_Title", "Title"))],
        ),
        _ => return None,
    };
    let current = lam.st.member.clone();
    let list = GridFieldList::data_list(DataList::create(class), move |_ds, object, _r| {
        Rc::new(SecurityRecord { object, current: current.clone(), full: OnceCell::new() }) as Rc<dyn GridRecord>
    });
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
