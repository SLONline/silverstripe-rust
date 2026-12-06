//! SilverStripe\Security\Permission – the ORM side (config) and checks used by Group.

use crate::orm::data_object::{DataObject, DataObjectHooks, OrmError};
use crate::orm::data_object_schema::{ClassSpec, Lit, DATA_OBJECT};
use crate::orm::data_list::DataList;
use crate::orm::data_object_schema::DataObjectSchema;
use crate::orm::DataStore;
use crate::security::permission_role_code;
use crate::php_serialize::PhpValue;

/// PHP class name `SilverStripe\Security\Permission`.
pub const CLASS: &str = "SilverStripe\\Security\\Permission";

/// Permission.privileged_permissions
pub fn privileged_permissions() -> Vec<String> {
    crate::core::config::config::Config::for_class("SilverStripe\\Security\\Permission").get_strings("privileged_permissions")
}

/// `Permission::GRANT_PERMISSION`
pub const GRANT_PERMISSION: i64 = 1;
/// `Permission::DENY_PERMISSION`
pub const DENY_PERMISSION: i64 = -1;
/// `Permission::INHERIT_PERMISSION`
pub const INHERIT_PERMISSION: i64 = 0;

/// ORM schema of Permission.
pub static SPEC: ClassSpec = ClassSpec {
    class: CLASS,
    parent: DATA_OBJECT,
    table_name: Some("Permission"),
    db: &[("Code", "Varchar(255)"), ("Arg", "Int"), ("Type", "Int(1)")],
    has_one: &[("Group", crate::security::group::CLASS)],
    has_many: &[],
    defaults: &[("Type", Lit::Int(1))],
    extensions: &[],
    cascade_deletes: &[],
    many_many: &[],
    belongs_many_many: &[],
    many_many_through: &[],
};

/// `Permission`: permission codes granted to groups, and the checks of them.
pub struct Permission;

/// `$arg` of check / grant / deny
enum Arg {
    Any,
    All,
    Id(PhpValue),
}

fn parse_arg(arg: &str) -> Result<Arg, OrmError> {
    match arg {
        "any" => Ok(Arg::Any),
        "all" => Ok(Arg::All),
        a if crate::view::field_type::is_numeric(a) => Ok(Arg::Id(PhpValue::str(a))),
        a => Err(OrmError::invalid_argument(format!("Permission::checkMember: bad arg '{a}'"))),
    }
}

thread_local! {
    /// Permission::$cache_permissions: the codes of a member by ID
    static CACHE_PERMISSIONS: std::cell::RefCell<std::collections::HashMap<i64, Vec<String>>> = std::cell::RefCell::new(std::collections::HashMap::new());
}

/// Permission.admin_implies_all
pub fn admin_implies_all() -> bool {
    crate::core::config::config::Config::for_class(CLASS).get_bool("admin_implies_all")
}

/// the "any" check of checkMember() over a member's codes
pub fn check_codes(perms: &[String], codes: &[&str], admin_implies_all: bool) -> bool {
    let mut code: Vec<&str> = codes.to_vec();
    for perm_code in codes {
        if *perm_code == "CMS_ACCESS" {
            //if they have admin rights OR they have an explicit access to the CMS then give permission
            if perms.iter().any(|p| (admin_implies_all && p == "ADMIN") || p.starts_with("CMS_ACCESS_")) {
                return true;
            }
        } else if perm_code.starts_with("CMS_ACCESS_") && !code.contains(&"CMS_ACCESS_LeftAndMain") {
            //cms_access_leftandmain means access to all CMS areas
            code.push("CMS_ACCESS_LeftAndMain");
        }
    }
    // if ADMIN has all privileges, then we need to push that code in
    if admin_implies_all {
        code.push("ADMIN");
    }
    code.iter().any(|c| perms.iter().any(|p| p == c))
}

fn placeholders(n: usize) -> String {
    vec!["?"; n].join(", ")
}

/// the "ID" column of the rows (else their first column)
fn ids_of(rows: Result<Vec<Vec<(String, PhpValue)>>, String>) -> Vec<i64> {
    rows.unwrap_or_default()
        .iter()
        .filter_map(|r| r.iter().find(|(k, _)| k == "ID").or(r.first()).map(|(_, v)| v.to_int()))
        .collect()
}

impl Permission {
    /// Group::anyGroupGrantsPermission(): a Permission row (or a role code of the groups' roles)
    /// grants one of the codes
    pub fn any_group_grants_permission(ds: &DataStore, group_ids: &[i64], codes: &[&str]) -> bool {
        if group_ids.is_empty() || codes.is_empty() {
            return false;
        }
        let ids = vec!["?"; group_ids.len()].join(", ");
        let cs = vec!["?"; codes.len()].join(", ");
        let mut params: Vec<PhpValue> = group_ids.iter().map(|i| PhpValue::Int(*i)).collect();
        params.extend(codes.iter().map(|c| PhpValue::Str(c.to_string())));
        let p = ds.prepared(
            &format!("SELECT COUNT(*) FROM \"Permission\" WHERE \"GroupID\" IN ({ids}) AND \"Code\" IN ({cs})"),
            &params,
        );
        let r = ds.prepared(
            &format!(
                "SELECT COUNT(*) FROM \"PermissionRoleCode\" INNER JOIN \"Group_Roles\" ON \"Group_Roles\".\"PermissionRoleID\" = \"PermissionRoleCode\".\"RoleID\" WHERE \"Group_Roles\".\"GroupID\" IN ({ids}) AND \"PermissionRoleCode\".\"Code\" IN ({cs})"
            ),
            &params,
        );
        let n = |x: Result<Vec<Vec<(String, PhpValue)>>, String>| {
            x.ok().and_then(|r| r.first().and_then(|r| r.first()).map(|(_, v)| v.to_int())).unwrap_or(0)
        };
        n(p) + n(r) > 0
    }
}

/// Permission::onBeforeWrite() only resets the permission cache
impl DataObjectHooks for Permission {
    fn on_before_write(&self, _ds: &DataStore, _obj: &mut DataObject) -> Result<(), crate::orm::data_object::OrmError> {
        // Just in case we've altered someone's permissions
        Permission::reset();
        Ok(())
    }

    fn indexes(&self) -> &'static [(&'static str, crate::orm::data_object_schema::IndexConfig)] {
        use crate::orm::data_object_schema::IndexConfig;
        &[("Code_GroupID", IndexConfig::Columns(&["Code", "GroupID"]))]
    }
}

/// One permission of PermissionProvider::providePermissions() (`'name'`, `'category'`, `'help'`,
/// `'sort'`; a plain string entry has no category and goes to "Other")
#[derive(Clone, Debug)]
pub struct PermissionDef {
    /// The permission code.
    pub code: String,
    /// The display name.
    pub name: String,
    /// The category (None for a plain string entry).
    pub category: Option<String>,
    /// The help text.
    pub help: Option<String>,
    /// The sort order.
    pub sort: i64,
}

impl PermissionDef {
    /// Builds a definition with a category.
    pub fn new(code: &str, name: String, category: String, help: Option<String>, sort: i64) -> PermissionDef {
        PermissionDef { code: code.to_string(), name, category: Some(category), help, sort }
    }
}

/// An entry of Permission::get_codes(): `['name' => …, 'help' => …, 'sort' => …]`
#[derive(Clone, Debug)]
pub struct PermissionCode {
    /// The permission code.
    pub code: String,
    /// The display name.
    pub name: String,
    /// The help text.
    pub help: Option<String>,
    /// The sort order.
    pub sort: i64,
}

/// PermissionProvider::providePermissions() of one implementor
pub type PermissionProviderFn = fn(&crate::view::Engine) -> Vec<PermissionDef>;

/// ClassInfo::implementorsOf(PermissionProvider) outside the framework (registered by the modules)
static PROVIDERS: std::sync::RwLock<Vec<PermissionProviderFn>> = std::sync::RwLock::new(Vec::new());

/// Add a PermissionProvider (once, at startup)
pub fn register_provider(f: PermissionProviderFn) {
    let mut p = PROVIDERS.write().unwrap();
    if !p.iter().any(|e| std::ptr::fn_addr_eq(*e, f)) {
        p.push(f);
    }
}

/// The framework's own providers: DevelopmentAdmin, TaskRunner, DbBuild, ConfigDump
fn framework_permissions(e: &crate::view::Engine) -> Vec<PermissionDef> {
    // DevelopmentAdmin::permissionsCategory()
    let dev = e.t("SilverStripe\\Dev\\DevelopmentAdmin.PERMISSIONS_CATEGORY", "Dev permissions", &[]);
    vec![
        PermissionDef::new(
            "ALL_DEV_ADMIN",
            e.t("SilverStripe\\Dev\\DevelopmentAdmin.ALL_DEV_ADMIN_DESCRIPTION", "Can view and execute all /dev endpoints", &[]),
            dev.clone(),
            Some(e.t("SilverStripe\\Dev\\DevelopmentAdmin.ALL_DEV_ADMIN_HELP", "Can view and execute all /dev endpoints", &[])),
            50,
        ),
        PermissionDef::new(
            "BUILDTASK_CAN_RUN",
            e.t("SilverStripe\\Dev\\TaskRunner.BUILDTASK_CAN_RUN_DESCRIPTION", "Can view and execute all /dev/tasks", &[]),
            dev.clone(),
            Some(e.t(
                "SilverStripe\\Dev\\TaskRunner.BUILDTASK_CAN_RUN_HELP",
                "Can view and execute all Build Tasks (/dev/tasks). This may still be overridden by individual task view permissions",
                &[],
            )),
            70,
        ),
        PermissionDef::new(
            "CAN_DEV_BUILD",
            e.t("SilverStripe\\Dev\\Command\\DbBuild.CAN_DEV_BUILD_DESCRIPTION", "Can execute /dev/build", &[]),
            dev.clone(),
            Some(e.t("SilverStripe\\Dev\\Command\\DbBuild.CAN_DEV_BUILD_HELP", "Can execute the build command (/dev/build).", &[])),
            100,
        ),
        PermissionDef::new(
            "CAN_DEV_CONFIG",
            e.t("SilverStripe\\Dev\\Command\\ConfigDump.CAN_DEV_CONFIG_DESCRIPTION", "Can view /dev/config", &[]),
            dev,
            Some(e.t("SilverStripe\\Dev\\Command\\ConfigDump.CAN_DEV_CONFIG_HELP", "Can view all application configuration (/dev/config).", &[])),
            100,
        ),
    ]
}

/// Permission::sort_permissions()
fn sort_permissions(a: &PermissionCode, b: &PermissionCode) -> std::cmp::Ordering {
    if a.sort == b.sort {
        a.name.as_bytes().cmp(b.name.as_bytes())
    } else {
        a.sort.cmp(&b.sort)
    }
}

impl Permission {
    /// $allCodes of Permission::get_codes(): the categories sorted, their codes in the providers' order
    fn all_codes(e: &crate::view::Engine, ds: &DataStore) -> Vec<(String, Vec<PermissionCode>)> {
        let mut all: Vec<(String, Vec<PermissionCode>)> = vec![];
        fn put(all: &mut Vec<(String, Vec<PermissionCode>)>, category: &str, code: PermissionCode) {
            let i = match all.iter().position(|(c, _)| c == category) {
                Some(i) => i,
                None => {
                    all.push((category.to_string(), vec![]));
                    all.len() - 1
                }
            };
            let list = &mut all[i].1;
            match list.iter_mut().find(|c| c.code == code.code) {
                Some(e) => *e = code,
                None => list.push(code),
            }
        }
        let admin_category = e.t(&format!("{CLASS}.AdminGroup"), "Administrator", &[]);
        put(
            &mut all,
            &admin_category,
            PermissionCode {
                code: "ADMIN".into(),
                name: e.t(&format!("{CLASS}.FULLADMINRIGHTS"), "Full administrative rights", &[]),
                help: Some(e.t(&format!("{CLASS}.FULLADMINRIGHTS_HELP"), "Implies and overrules all other assigned permissions.", &[])),
                sort: 100000,
            },
        );
        let mut providers: Vec<PermissionProviderFn> = vec![framework_permissions];
        providers.extend(PROVIDERS.read().unwrap().iter().copied());
        for p in providers {
            for d in p(e) {
                let category = d.category.clone().unwrap_or_else(|| "Other".into());
                put(&mut all, &category, PermissionCode { code: d.code, name: d.name, help: d.help, sort: d.sort });
            }
        }
        // Include other permissions from the database which aren't included above
        let known: Vec<String> = all.iter().flat_map(|(_, l)| l.iter().map(|c| c.code.clone())).collect();
        let mut sql = "SELECT DISTINCT \"Permission\".\"Code\" FROM \"Permission\" WHERE \"Permission\".\"Code\" NOT IN (?".to_string();
        let mut params = vec![PhpValue::str("")];
        for k in &known {
            sql.push_str(", ?");
            params.push(PhpValue::Str(k.clone()));
        }
        sql.push(')');
        for row in ds.prepared(&sql, &params).unwrap_or_default() {
            if let Some((_, v)) = row.first() {
                if v.is_null() {
                    continue;
                }
                let code = v.to_php_string();
                put(&mut all, "Other", PermissionCode { code: code.clone(), name: code, help: None, sort: 0 });
            }
        }
        // Don't let people hijack ADMIN rights: unset($allCodes['ADMIN']) drops a category named ADMIN, which
        // no provider uses
        // ksort($allCodes)
        all.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));
        all
    }

    /// Permission::get_codes(true): the codes by category (categories sorted, codes by sort, then name)
    pub fn get_codes(e: &crate::view::Engine, ds: &DataStore) -> Vec<(String, Vec<PermissionCode>)> {
        let mut all = Self::all_codes(e, ds);
        for (_, list) in all.iter_mut() {
            list.sort_by(sort_permissions);
        }
        all
    }

    /// Permission::get_codes(false): the codes of the sorted categories merged (array_merge: a code of a
    /// later category replaces the earlier one in place), each category in the providers' order
    pub fn get_codes_flat(e: &crate::view::Engine, ds: &DataStore) -> Vec<PermissionCode> {
        let mut out: Vec<PermissionCode> = vec![];
        for (_, list) in Self::all_codes(e, ds) {
            for c in list {
                match out.iter_mut().find(|x| x.code == c.code) {
                    Some(x) => *x = c,
                    None => out.push(c),
                }
            }
        }
        out
    }

    /// Permission::grant($groupID, $code, $arg): give a group a permission (an existing row of the code is
    /// re-used); Err is the InvalidArgumentException of a bad arg
    pub fn grant(ds: &DataStore, group_id: i64, code: &str) -> Result<DataObject, OrmError> {
        Self::grant_arg(ds, group_id, code, "any")
    }

    /// `Permission::grant($groupID, $code, $arg)` with an explicit arg (`any`, `all` or an ID).
    pub fn grant_arg(ds: &DataStore, group_id: i64, code: &str, arg: &str) -> Result<DataObject, OrmError> {
        Self::set_type(ds, group_id, code, arg, GRANT_PERMISSION)
    }

    /// Permission::deny($groupID, $code, $arg)
    pub fn deny(ds: &DataStore, group_id: i64, code: &str, arg: &str) -> Result<DataObject, OrmError> {
        Self::set_type(ds, group_id, code, arg, DENY_PERMISSION)
    }

    fn set_type(ds: &DataStore, group_id: i64, code: &str, arg: &str, ty: i64) -> Result<DataObject, OrmError> {
        use crate::orm::data_list::DataList;
        let existing = DataList::create(CLASS)
            .filter("GroupID", PhpValue::Int(group_id))
            .filter("Code", PhpValue::str(code))
            .to_vec(ds)
            ?;
        let mut perm = match existing.into_iter().last() {
            Some(p) => p,
            None => {
                let mut p = DataObject::create(ds, CLASS);
                p.set(ds, "GroupID", PhpValue::Int(group_id));
                p.set(ds, "Code", PhpValue::str(code));
                p
            }
        };
        perm.set(ds, "Type", PhpValue::Int(ty));
        // Arg component
        match parse_arg(arg)? {
            Arg::Any => {}
            Arg::All => perm.set(ds, "Arg", PhpValue::Int(-1)),
            Arg::Id(v) => perm.set(ds, "Arg", v),
        }
        perm.write(ds)?;
        Ok(perm)
    }

    /// Permission::get_groups_by_permission($codes): the IDs of the groups granting one of the codes
    /// directly or through a role (the distinct records of Group::get() with its joins, unsorted)
    pub fn get_groups_by_permission(ds: &DataStore, code: &str) -> Vec<i64> {
        let mut ids = Self::get_groups_by_permissions(ds, &[code]);
        ids.sort();
        ids.dedup();
        ids
    }

    /// The IDs of the groups granting any of the codes directly or through a role (`SELECT DISTINCT`, unsorted).
    pub fn get_groups_by_permissions(ds: &DataStore, codes: &[&str]) -> Vec<i64> {
        let ph = placeholders(codes.len());
        let mut params: Vec<PhpValue> = codes.iter().map(|c| PhpValue::str(*c)).collect();
        params.extend(codes.iter().map(|c| PhpValue::str(*c)));
        ids_of(ds.prepared(
            &format!(
                "SELECT DISTINCT \"Group\".* FROM \"Group\" LEFT JOIN \"Permission\" ON \"Permission\".\"GroupID\" = \"Group\".\"ID\" LEFT JOIN \"Group_Roles\" ON \"Group_Roles\".\"GroupID\" = \"Group\".\"ID\" LEFT JOIN \"PermissionRole\" ON \"Group_Roles\".\"PermissionRoleID\" = \"PermissionRole\".\"ID\" LEFT JOIN \"PermissionRoleCode\" ON \"PermissionRoleCode\".\"RoleID\" = \"PermissionRole\".\"ID\" WHERE (\"PermissionRoleCode\".\"Code\" IN ({ph}) OR \"Permission\".\"Code\" IN ({ph}))"
            ),
            &params,
        ))
    }

    /// Permission::get_members_by_permission($code): the IDs of the members of the granting groups and
    /// their descendants (the distinct records of Member::get() over Group_Members, Member default sort)
    pub fn get_members_by_permission(ds: &DataStore, codes: &[&str]) -> Vec<i64> {
        let toplevel = Self::get_groups_by_permissions(ds, codes);
        let mut group_ids: Vec<i64> = vec![];
        for g in toplevel {
            group_ids.extend(crate::security::group::collate_family_ids(ds, g));
        }
        if group_ids.is_empty() {
            return vec![];
        }
        let params: Vec<PhpValue> = group_ids.iter().map(|i| PhpValue::Int(*i)).collect();
        ids_of(ds.prepared(
            &format!(
                "SELECT DISTINCT \"Member\".* FROM \"Member\" LEFT JOIN \"Group_Members\" ON \"Member\".\"ID\" = \"Group_Members\".\"MemberID\" LEFT JOIN \"Group\" ON \"Group_Members\".\"GroupID\" = \"Group\".\"ID\" WHERE (\"Group\".\"ID\" IN ({})) ORDER BY \"Member\".\"Surname\" ASC, \"Member\".\"FirstName\" ASC",
                placeholders(group_ids.len())
            ),
            &params,
        ))
    }

    /// Permission::groupList($memberID): the IDs of the member's groups (`$member->Groups()`, the direct
    /// ones and their ancestors, unsorted); None without such a member
    pub fn group_list(ds: &DataStore, member_id: i64) -> Option<Vec<i64>> {
        // Member::get()->setUseCache(true)->byID($memberID)
        DataList::create(crate::security::member::CLASS).set_use_cache(true).by_id(ds, member_id).ok()??;
        // $member->Groups()->sort(null)->column('ID'): disabling sort improves performance
        let groups = crate::security::member_group_set::MemberGroupSet::new(member_id).list(ds).sort_string(None).ok()?;
        Some(groups.column(ds, "ID").unwrap_or_default().iter().map(|v| v.to_int()).collect())
    }

    /// Permission::permissions_for_member($memberID): the unique codes granted to the member's groups and
    /// the codes of their roles that a group does not deny
    pub fn permissions_for_member(ds: &DataStore, member_id: i64) -> Vec<String> {
        let group_ids = Self::group_list(ds, member_id).unwrap_or_default();
        if group_ids.is_empty() {
            return vec![];
        }
        let ids = || PhpValue::list(group_ids.iter().map(|i| PhpValue::Int(*i)).collect());
        let codes = || -> Result<Vec<PhpValue>, String> {
            // Get the allowed permissions for this user based on the permissions assigned directly to its
            // groups, and the permissions assigned to roles on its groups.
            let allowed = DataList::create(CLASS).filter_by(&[("Type", PhpValue::Int(GRANT_PERMISSION)), ("GroupID", ids())])?;
            // These permissions are explicitly NOT allowed and need to be excluded from the PermissionRoleCode set
            let denied = DataList::create(CLASS).filter_by(&[("Type", PhpValue::Int(DENY_PERMISSION)), ("GroupID", ids())])?;
            // Get permission codes from roles these groups are assigned to, excluding the denied list above.
            let mut role_codes = DataList::create(permission_role_code::CLASS).filter_by(&[("GroupID", ids())])?.exclude_by_list(&denied, "Code", "Code")?;
            // Apply necessary joins
            role_codes.apply_relation_field("Role.Groups.ID", false)?;
            // the SQLSelect of the query fetches only the "Code" column; the queries are unioned so
            // PermissionRoleCode.Code and Permission.Code are together
            let mut role_codes_query = role_codes.get_finalised_query(None, ds.get_stage()).map_err(|e| e.message)?;
            let code_column = DataObjectSchema::sql_column_for_field(permission_role_code::CLASS, "Code", "")?;
            role_codes_query.set_select(&[code_column.as_str()]);
            let allowed = allowed.try_alter_data_query(|q| q.union_select(role_codes_query, None).map(|_| ()))?;
            // Return all unique allowed permission codes for this member
            allowed.column_unique(ds, "Code").map_err(|e| e.message)
        };
        codes().unwrap_or_default().iter().map(|v| v.to_php_string()).collect()
    }

    /// Permission::reset(): forget the cached permissions of the members
    pub fn reset() {
        CACHE_PERMISSIONS.with(|c| c.borrow_mut().clear());
    }

    /// Permission::check($code, $arg, $member, $strict) for the member (None = no current user: false)
    pub fn check(ds: &DataStore, codes: &[&str], arg: &str, member_id: Option<i64>, strict: bool) -> Result<bool, OrmError> {
        match member_id {
            Some(id) => Self::check_member(ds, id, codes, arg, strict),
            None => Ok(false),
        }
    }

    /// Permission::checkMember($member, $code, $arg, $strict): with arg "any" the member's cached
    /// codes (CMS_ACCESS: any CMS_ACCESS_ code; a CMS_ACCESS_ code also matches CMS_ACCESS_LeftAndMain;
    /// ADMIN implies all with admin_implies_all), else the Permission rows of the arg
    pub fn check_member(ds: &DataStore, member_id: i64, codes: &[&str], arg: &str, _strict: bool) -> Result<bool, OrmError> {
        if member_id == 0 {
            return Ok(false);
        }
        let admin_implies_all = admin_implies_all();
        if arg == "any" {
            let perms = CACHE_PERMISSIONS.with(|c| c.borrow_mut().entry(member_id).or_insert_with(|| Self::permissions_for_member(ds, member_id)).clone());
            return Ok(check_codes(&perms, codes, admin_implies_all));
        }
        let mut code_params: Vec<PhpValue> = codes.iter().map(|c| PhpValue::str(*c)).collect();
        let code_clause = placeholders(codes.len());
        let admin_clause = if admin_implies_all { ", ?" } else { "" };
        let Some(group_params) = Self::group_list(ds, member_id).filter(|g| !g.is_empty()) else {
            return Ok(false);
        };
        let group_clause = placeholders(group_params.len());
        let arg = parse_arg(arg)?;
        let (arg_clause, arg_params) = match arg {
            Arg::Any => ("", vec![]),
            Arg::All => (" AND \"Arg\" = ?", vec![PhpValue::Int(-1)]),
            Arg::Id(v) => ("AND \"Arg\" IN (?, ?) ", vec![PhpValue::Int(-1), v]),
        };
        if admin_implies_all {
            code_params.push(PhpValue::str("ADMIN"));
        }
        code_params.push(PhpValue::Int(GRANT_PERMISSION));
        code_params.extend(group_params.iter().map(|i| PhpValue::Int(*i)));
        code_params.extend(arg_params);
        let found = ids_of(ds.prepared(
            &format!("SELECT \"ID\" FROM \"Permission\" WHERE (\"Code\" IN ({code_clause} {admin_clause}) AND \"Type\" = ? AND \"GroupID\" IN ({group_clause}) {arg_clause})"),
            &code_params,
        ));
        // the ID of the permission is truthy; strict checking off only adds a query that changes nothing
        Ok(found.first().is_some_and(|id| *id != 0))
    }

    /// Permission::get_template_global_variables(): `$HasPerm(code)` is Permission::check()
    pub fn get_template_global_variables() -> Vec<(&'static str, &'static str)> {
        vec![("HasPerm", "check")]
    }

    /// The codes of the Permission rows of a group (`$group->Permissions()`)
    pub fn group_codes(ds: &DataStore, group_id: i64) -> Vec<String> {
        ds.prepared("SELECT \"Code\" FROM \"Permission\" WHERE \"GroupID\" = ? ORDER BY \"ID\"", &[PhpValue::Int(group_id)])
            .unwrap_or_default()
            .iter()
            .filter_map(|r| r.first().map(|(_, v)| v.to_php_string()))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// the outputs of Permission's static methods for every member of the database `SS_DATABASE_NAME`
    /// (compare with PHP: `cargo test -- --ignored permission_dump --nocapture`)
    #[test]
    #[ignore]
    fn permission_dump() {
        let _lock = crate::core::config::config::Config::test_lock();
        let db = std::env::var("SS_DATABASE_NAME").unwrap_or_else(|_| "ss_rust_wt5".into());
        let cfg = crate::orm::DbConfig { host: "127.0.0.1".into(), port: 3306, user: "root".into(), pass: "root".into(), name: db };
        let pool = crate::orm::pool(&cfg, 2);
        let ds = DataStore::new(pool.get_conn().unwrap(), std::path::PathBuf::from("."));
        let members = ids_of(ds.prepared("SELECT \"ID\" FROM \"Member\" ORDER BY \"ID\"", &[]));
        let checks: [&[&str]; 7] = [&["ADMIN"], &["CMS_ACCESS"], &["CMS_ACCESS_AssetAdmin"], &["VIEW_DRAFT_CONTENT"], &["EDIT_X"], &["EDIT_Y", "SITETREE_REORGANISE"], &["CMS_ACCESS_LeftAndMain"]];
        for id in members.iter().copied().chain([0, 99]) {
            println!("M {id} groups={:?} perms={:?}", Permission::group_list(&ds, id), Permission::permissions_for_member(&ds, id));
            for codes in checks {
                let r: Vec<String> = ["any", "all", "5", "7", "x"]
                    .iter()
                    .map(|arg| match Permission::check_member(&ds, id, codes, arg, true) {
                        Ok(b) => (b as i32).to_string(),
                        Err(e) => e.message,
                    })
                    .collect();
                println!("  {codes:?}: {}", r.join(" | "));
            }
        }
        for codes in [&["ADMIN"][..], &["CMS_ACCESS_CMSMain"], &["VIEW_DRAFT_CONTENT", "SITETREE_GRANT_ACCESS"], &["NONE"]] {
            println!("G {codes:?}: {:?} members={:?}", Permission::get_groups_by_permissions(&ds, codes), Permission::get_members_by_permission(&ds, codes));
        }
        println!("family 1: {:?}", crate::security::group::collate_family_ids(&ds, 1));
    }
}
