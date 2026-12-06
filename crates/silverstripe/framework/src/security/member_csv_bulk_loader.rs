//! `SilverStripe\Security\MemberCsvBulkLoader` – imports members (duplicates by ID or Email) and adds them to
//! predefined groups and to the groups of the `Groups` column (codes separated by comma, a missing group is
//! created).

use std::collections::HashMap;

use crate::core::convert;
use crate::dev::bulk_loader::{BulkLoader, BulkLoaderSettings, ImportSpec, LoaderError};
use crate::dev::bulk_loader_result::BulkLoaderResult;
use crate::dev::csv_bulk_loader::{CsvBulkLoader, DuplicateCheck};
use crate::orm::data_list::DataList;
use crate::orm::data_object::{DataObject, OrmError};
use crate::orm::many_many_list::ManyManyList;
use crate::orm::DataStore;
use crate::php_serialize::PhpValue;
use crate::security::group;
use crate::security::member;
use crate::view::i18n::Translator;

/// PHP class name `SilverStripe\Security\MemberCsvBulkLoader`.
pub const CLASS: &str = "SilverStripe\\Security\\MemberCsvBulkLoader";

/// Member::fieldLabels(false): the labels Member sets itself
const LABELS: &[(&str, &str, &str)] = &[
    ("FirstName", "SilverStripe\\Security\\Member.FIRSTNAME", "First Name"),
    ("Surname", "SilverStripe\\Security\\Member.SURNAME", "Surname"),
    ("Email", "SilverStripe\\Security\\Member.EMAIL", "Email"),
    ("Password", "SilverStripe\\Security\\Member.db_Password", "Password"),
    ("PasswordExpiry", "SilverStripe\\Security\\Member.db_PasswordExpiry", "Password Expiry Date"),
    ("LockedOutUntil", "SilverStripe\\Security\\Member.db_LockedOutUntil", "Locked out until"),
    ("Locale", "SilverStripe\\Security\\Member.db_Locale", "Interface Locale"),
];

/// hasOne() + hasMany() + manyMany() of Member with its extensions (session-manager, the link and file
/// tracking of many_many through, whose description is the relation name)
const RELATIONS: &[(&str, &str)] = &[
    ("LoginSessions", "SilverStripe\\SessionManager\\Models\\LoginSession"),
    ("LoggedPasswords", "SilverStripe\\Security\\MemberPassword"),
    ("RememberLoginHashes", "SilverStripe\\Security\\RememberLoginHash"),
    ("LinkTracking", "LinkTracking"),
    ("FileTracking", "FileTracking"),
    ("Groups", "SilverStripe\\Security\\Group"),
];

#[derive(Clone)]
/// `MemberCsvBulkLoader`: a CsvBulkLoader for members.
pub struct MemberCsvBulkLoader {
    /// The underlying CSV bulk loader.
    pub csv: CsvBulkLoader,
    /// setGroups(): the IDs of the groups every imported member is added to
    pub groups: Vec<i64>,
}

impl MemberCsvBulkLoader {
    /// `MemberCsvBulkLoader::__construct($objectClass = null)`: defaults to Member.
    pub fn new(object_class: Option<&str>) -> MemberCsvBulkLoader {
        let mut csv = CsvBulkLoader::new(object_class.unwrap_or(member::CLASS));
        csv.duplicate_checks = vec![("ID".into(), DuplicateCheck::Field("ID".into())), ("Email".into(), DuplicateCheck::Field("Email".into()))];
        csv.spec_db = member::SPEC.db;
        csv.spec_labels = LABELS;
        csv.spec_relations = RELATIONS.to_vec();
        MemberCsvBulkLoader { csv, groups: vec![] }
    }

    /// `$member->Groups()->add($group)`
    fn add_to_group(ds: &DataStore, member_id: i64, group: &DataObject) -> Result<(), OrmError> {
        match ManyManyList::for_relation(group, "Members") {
            Some(list) => list.add(ds, member_id),
            None => Err(OrmError::logic("Group has no Members relation")),
        }
    }
}

impl BulkLoader for MemberCsvBulkLoader {
    fn settings(&self) -> &BulkLoaderSettings {
        &self.csv.bulk
    }
    fn settings_mut(&mut self) -> &mut BulkLoaderSettings {
        &mut self.csv.bulk
    }
    fn process_all(&self, ds: &DataStore, t: &Translator, filepath: &str, data: &[u8], preview: bool) -> Result<(BulkLoaderResult, String), LoaderError> {
        self.csv.process_all_with(self, ds, t, filepath, data, preview)
    }

    /// MemberCsvBulkLoader::processRecord()
    fn process_record(&self, ds: &DataStore, t: &Translator, record: &[(String, PhpValue)], results: &mut BulkLoaderResult, preview: bool) -> Result<i64, LoaderError> {
        let obj_id = self.csv.process_record_base(ds, t, record, results, preview)?;
        let mut cache_group_by_code: HashMap<String, DataObject> = HashMap::new();
        // Add to predefined groups
        for id in &self.groups {
            if let Some(g) = DataObject::get_by_id(ds, group::CLASS, *id)? {
                MemberCsvBulkLoader::add_to_group(ds, obj_id, &g)?;
            }
        }
        // Add to groups defined in CSV
        let groups = record.iter().find(|(k, _)| k == "Groups").map(|(_, v)| v.clone()).unwrap_or(PhpValue::Null);
        if groups.truthy() {
            for group_code in groups.to_php_string().split(',') {
                let group_code = convert::raw2url(group_code);
                if cache_group_by_code.contains_key(&group_code) {
                    continue;
                }
                let g = match DataList::create(group::CLASS).filter("Code", PhpValue::Str(group_code.clone())).first(ds)? {
                    Some(g) => g,
                    None => {
                        let mut g = DataObject::create(ds, group::CLASS);
                        g.set(ds, "Code", PhpValue::Str(group_code.clone()));
                        g.set(ds, "Title", PhpValue::Str(group_code.clone()));
                        g.write(ds)?;
                        g
                    }
                };
                MemberCsvBulkLoader::add_to_group(ds, obj_id, &g)?;
                cache_group_by_code.insert(group_code, g);
            }
        }
        Ok(obj_id)
    }

    fn get_import_spec(&self, t: &Translator) -> ImportSpec {
        self.csv.import_spec(t)
    }
}
