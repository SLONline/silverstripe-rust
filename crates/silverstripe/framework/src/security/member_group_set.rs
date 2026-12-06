//! `SilverStripe\Security\Member_GroupSet` – `$member->Groups()`: the groups the member is directly in plus
//! all their ancestors; writes (add/removeAll) touch only the member's own Group_Members rows.

use crate::orm::data_list::DataList;
use crate::orm::DataStore;
use crate::security::group::CLASS as GROUP_CLASS;
use crate::php_serialize::PhpValue;
use crate::security::permission::Permission;
use crate::security::Member;

/// `Member_GroupSet`: the groups of a member, including inherited ones.
pub struct MemberGroupSet {
    /// getForeignID(): the member's ID
    pub foreign_id: i64,
}

fn column(ds: &DataStore, sql: &str, params: &[PhpValue]) -> Vec<i64> {
    ds.prepared(sql, params).unwrap_or_default().iter().filter_map(|r| r.first().map(|(_, v)| v.to_int())).collect()
}

fn placeholders(n: usize) -> String {
    vec!["?"; n].join(", ")
}

impl MemberGroupSet {
    /// The group set of a member ID.
    pub fn new(member_id: i64) -> Self {
        MemberGroupSet { foreign_id: member_id }
    }

    /// ManyManyList::foreignIDFilter() → the IDs of the directly applied groups (Group_Members)
    pub fn direct_group_ids(&self, ds: &DataStore) -> Vec<i64> {
        column(ds, "SELECT \"Group_Members\".\"GroupID\" FROM \"Group_Members\" WHERE (\"Group_Members\".\"MemberID\" = ?)", &[PhpValue::Int(self.foreign_id)])
    }

    /// foreignIDFilter(): the direct groups, then their ancestors level by level (array_merge keeps
    /// duplicates, as PHP's `IN (...)` list does); empty = `"Group"."ID" = 0`
    pub fn foreign_id_filter(&self, ds: &DataStore) -> Vec<i64> {
        let mut group_ids = self.direct_group_ids(ds);
        let mut all = Vec::new();
        while !group_ids.is_empty() {
            all.extend(group_ids.iter().copied());
            // DataObject::get(Group::class)->sort(null)->byIDs($groupIDs)->column("ParentID"), array_filter()
            group_ids = DataList::create(GROUP_CLASS)
                .sort_string(None)
                .map(|l| l.by_ids(&group_ids))
                .and_then(|l| l.column(ds, "ParentID").map_err(|e| e.message))
                .unwrap_or_default()
                .iter()
                .map(|v| v.to_int())
                .filter(|p| *p != 0)
                .collect();
        }
        all
    }

    /// The set as a `Group` DataList: the Group default sort, filtered by foreignIDFilter() (the join to
    /// Group_Members is not made, see linkJoinTable())
    pub fn list(&self, ds: &DataStore) -> DataList {
        let ids = self.foreign_id_filter(ds);
        DataList::create(GROUP_CLASS).alter_data_query(|q| {
            if ids.is_empty() {
                q.where_("\"Group\".\"ID\" = ?", vec![PhpValue::Int(0)]);
            } else {
                q.where_(&format!("\"Group\".\"ID\" IN ({})", placeholders(ids.len())), ids.iter().map(|i| PhpValue::Int(*i)).collect());
            }
        })
    }

    /// The IDs of the groups of the set in the Group default sort
    pub fn group_ids(&self, ds: &DataStore) -> Vec<i64> {
        self.list(ds).column(ds, "ID").unwrap_or_default().iter().map(|v| v.to_int()).collect()
    }

    /// canAddGroups(): Member::onChangeGroups() – no admin group unless the current user or the member is an admin
    pub fn can_add_groups(&self, ds: &DataStore, item_ids: &[i64], current_user: Option<&Member>) -> bool {
        if item_ids.is_empty() {
            return true;
        }
        let Some(member) = Member::by_id(ds, self.foreign_id) else {
            return true;
        };
        // disallowedGroups()
        if current_user.is_some_and(|u| u.has_permission(&["ADMIN"])) || member.has_permission(&["ADMIN"]) {
            return true;
        }
        let disallowed = Permission::get_groups_by_permission(ds, "ADMIN");
        !item_ids.iter().any(|i| disallowed.contains(i))
    }

    /// add(): the Group_Members row when the group may be added (ManyManyList::add() skips an existing row)
    pub fn add(&self, ds: &DataStore, group_id: i64, current_user: Option<&Member>) -> Result<(), String> {
        if !self.can_add_groups(ds, &[group_id], current_user) {
            return Ok(());
        }
        let p = [PhpValue::Int(self.foreign_id), PhpValue::Int(group_id)];
        let exists = column(ds, "SELECT COUNT(*) FROM \"Group_Members\" WHERE \"MemberID\" = ? AND \"GroupID\" = ?", &p);
        if exists.first().copied().unwrap_or(0) == 0 {
            ds.prepared_exec("INSERT INTO \"Group_Members\" (\"MemberID\", \"GroupID\") VALUES (?, ?)", &p).map(|_| ())?;
        }
        Ok(())
    }

    /// removeAll(): only the member's direct rows (foreignIDWriteFilter())
    pub fn remove_all(&self, ds: &DataStore) -> Result<(), String> {
        ds.prepared_exec("DELETE FROM \"Group_Members\" WHERE (\"Group_Members\".\"MemberID\" = ?)", &[PhpValue::Int(self.foreign_id)]).map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `$member->Groups()->column('ID')` of every member of the database `SS_DATABASE_NAME`
    /// (compare with PHP: `cargo test -- --ignored member_group_set_dump --nocapture`)
    #[test]
    #[ignore]
    fn member_group_set_dump() {
        let db = std::env::var("SS_DATABASE_NAME").unwrap_or_else(|_| "ss_rust_wt2".into());
        let cfg = crate::orm::DbConfig { host: "127.0.0.1".into(), port: 3306, user: "root".into(), pass: "root".into(), name: db };
        let pool = crate::orm::pool(&cfg, 2);
        let ds = DataStore::new(pool.get_conn().unwrap(), std::path::PathBuf::from("."));
        for id in column(&ds, "SELECT \"ID\" FROM \"Member\" ORDER BY \"ID\"", &[]) {
            println!("GS {id}: {:?}", MemberGroupSet::new(id).group_ids(&ds));
        }
    }
}
