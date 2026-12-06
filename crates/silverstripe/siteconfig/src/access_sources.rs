//! The Group and Member sources of the access fields (SiteConfig::getCMSFields(), SiteTree::getSettingsFields()):
//! all groups with their breadcrumbs, Permission::get_groups_by_permission(), and `Member::get()` as the
//! source of a SearchableMultiDropdownField.

use std::rc::Rc;

use admin::left_and_main::LeftAndMain;
use framework::forms::searchable_multi_dropdown_field::SearchableDropdownSource;
use framework::orm::DataStore;
use framework::php_serialize::PhpValue;

/// `ID`, `Title`, `ParentID` of all groups (Group.default_sort: Sort)
pub fn all_groups(store: &DataStore) -> Vec<(i64, String, i64)> {
    store
        .prepared("SELECT \"ID\", \"Title\", \"ParentID\" FROM \"Group\" ORDER BY \"Sort\", \"ID\"", &[])
        .unwrap_or_default()
        .iter()
        .map(|r| {
            let get = |i: usize| r.get(i).map(|(_, v)| v.clone()).unwrap_or(PhpValue::Null);
            (get(0).to_int(), get(1).to_php_string(), get(2).to_int())
        })
        .collect()
}

/// Hierarchy::getBreadcrumbs($separator) of a group
pub fn group_breadcrumbs(groups: &[(i64, String, i64)], id: i64, separator: &str) -> String {
    let mut crumbs = vec![];
    let mut cur = groups.iter().find(|g| g.0 == id);
    let mut seen = vec![];
    while let Some(g) = cur {
        if seen.contains(&g.0) {
            break;
        }
        seen.push(g.0);
        crumbs.insert(0, g.1.clone());
        cur = if g.2 != 0 { groups.iter().find(|p| p.0 == g.2) } else { None };
    }
    crumbs.join(separator)
}

/// Permission::get_groups_by_permission($codes) mapped to `ID => getBreadcrumbs(' > ')`
pub fn groups_by_permission(store: &DataStore, codes: &[&str]) -> Vec<(i64, String)> {
    let placeholders = vec!["?"; codes.len()].join(", ");
    let sql = format!(
        "SELECT DISTINCT \"Group\".\"ID\", \"Group\".\"Sort\" FROM \"Group\" \
         LEFT JOIN \"Permission\" ON \"Permission\".\"GroupID\" = \"Group\".\"ID\" \
         LEFT JOIN \"Group_Roles\" ON \"Group_Roles\".\"GroupID\" = \"Group\".\"ID\" \
         LEFT JOIN \"PermissionRole\" ON \"Group_Roles\".\"PermissionRoleID\" = \"PermissionRole\".\"ID\" \
         LEFT JOIN \"PermissionRoleCode\" ON \"PermissionRoleCode\".\"RoleID\" = \"PermissionRole\".\"ID\" \
         WHERE (\"PermissionRoleCode\".\"Code\" IN ({placeholders}) OR \"Permission\".\"Code\" IN ({placeholders})) \
         ORDER BY \"Group\".\"Sort\""
    );
    let params: Vec<PhpValue> = codes.iter().chain(codes.iter()).map(|c| PhpValue::str(*c)).collect();
    let ids: Vec<i64> = store.prepared(&sql, &params).unwrap_or_default().iter().filter_map(|r| r.first().map(|(_, v)| v.to_int())).collect();
    let groups = all_groups(store);
    ids.iter().map(|id| (*id, group_breadcrumbs(&groups, *id, " > "))).collect()
}

/// `Member::get()` (Member.default_sort: Surname, FirstName) with Member::getTitle() as the label
pub struct MemberSource {
    /// The CMS controller the source is used in.
    pub controller: Rc<LeftAndMain>,
}

impl MemberSource {
    fn query(&self, where_ids: Option<&[i64]>) -> Vec<(i64, PhpValue)> {
        match where_ids {
            Some(ids) => {
                let cond = format!("\"ID\" IN ({})", vec!["?"; ids.len()].join(", "));
                self.select(Some(&cond), ids.iter().map(|i| PhpValue::Int(*i)).collect(), None)
            }
            None => self.select(None, vec![], None),
        }
    }

    /// `Member::get()->where($cond)` in the default sort (Surname, FirstName): `[ID, getTitle()]`
    fn select(&self, cond: Option<&str>, params: Vec<PhpValue>, limit: Option<i64>) -> Vec<(i64, PhpValue)> {
        let mut sql = "SELECT \"ID\", \"FirstName\", \"Surname\" FROM \"Member\"".to_string();
        if let Some(cond) = cond {
            sql.push_str(&format!(" WHERE {cond}"));
        }
        sql.push_str(" ORDER BY \"Surname\", \"FirstName\"");
        if let Some(limit) = limit {
            sql.push_str(&format!(" LIMIT {limit}"));
        }
        self.controller
            .st
            .store
            .prepared(&sql, &params)
            .unwrap_or_default()
            .iter()
            .map(|r| {
                let get = |i: usize| r.get(i).map(|(_, v)| v.to_php_string()).unwrap_or_default();
                let (first, surname) = (get(1), get(2));
                // Member::getTitle(): "Surname, FirstName"
                let title = match (surname.is_empty(), first.is_empty()) {
                    (false, false) => PhpValue::Str(format!("{surname}, {first}")),
                    (false, true) => PhpValue::Str(surname),
                    (true, false) => PhpValue::Str(first),
                    (true, true) => PhpValue::Null,
                };
                (r.first().map(|(_, v)| v.to_int()).unwrap_or(0), title)
            })
            .collect()
    }
}

impl SearchableDropdownSource for MemberSource {
    fn items(&self, _label_field: &str) -> Vec<(i64, PhpValue)> {
        self.query(None)
    }
    fn by_ids(&self, ids: &[i64], _label_field: &str) -> Vec<(i64, PhpValue)> {
        self.query(Some(ids))
    }
    /// The label field Title is a getter, so the general search field `q` of Member's default SearchContext:
    /// general_search_split_terms, each term a PartialMatchFilter across the searchable_fields (FirstName,
    /// Surname, Email); no sort (the default sort), the lazy load limit
    fn search(&self, term: &str, _label_field: &str, limit: i64) -> Vec<(i64, PhpValue)> {
        // SearchContext::getQuery(): an empty search value is not applied
        if term.is_empty() {
            return self.select(None, vec![], Some(limit));
        }
        let mut groups = vec![];
        let mut params = vec![];
        for t in term.split(' ') {
            // PartialMatchFilter: LIKE '%term%' with the LIKE wildcards escaped
            let like = format!("%{}%", t.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_"));
            groups.push(
                ["FirstName", "Surname", "Email"].iter().map(|f| format!("\"Member\".\"{f}\" LIKE ?")).collect::<Vec<_>>().join(" OR "),
            );
            params.extend(std::iter::repeat_n(PhpValue::Str(like), 3));
        }
        let cond = groups.iter().map(|g| format!("({g})")).collect::<Vec<_>>().join(" AND ");
        self.select(Some(&cond), params, Some(limit))
    }
}
