//! `SilverStripe\Security\GroupCsvBulkLoader` – imports groups matched by their Code, with the parent of the
//! `ParentCode` column and the additive permission codes of the `PermissionCodes` column.

use crate::dev::bulk_loader::{BulkLoader, BulkLoaderSettings, ImportSpec, LoaderError};
use crate::dev::bulk_loader_result::BulkLoaderResult;
use crate::dev::csv_bulk_loader::{CsvBulkLoader, DuplicateCheck};
use crate::orm::data_list::DataList;
use crate::orm::data_object::DataObject;
use crate::orm::DataStore;
use crate::php_serialize::PhpValue;
use crate::security::{group, permission};
use crate::view::i18n::Translator;

/// PHP class name `SilverStripe\Security\GroupCsvBulkLoader`.
pub const CLASS: &str = "SilverStripe\\Security\\GroupCsvBulkLoader";

/// Group::fieldLabels(false): the labels Group sets itself
const LABELS: &[(&str, &str, &str)] = &[
    ("Title", "SilverStripe\\Security\\Group.GROUPNAME", "Group name"),
    ("Description", "SilverStripe\\Security\\Group.Description", "Description"),
    ("Code", "SilverStripe\\Security\\Group.Code", "Group Code"),
    ("Locked", "SilverStripe\\Security\\Group.Locked", "Locked?"),
    ("Sort", "SilverStripe\\Security\\Group.Sort", "Sort Order"),
];

/// hasOne() + hasMany() + manyMany() of Group with its extensions (the link and file tracking of many_many
/// through, whose description is the relation name)
const RELATIONS: &[(&str, &str)] = &[
    ("Parent", "SilverStripe\\Security\\Group"),
    ("Permissions", "SilverStripe\\Security\\Permission"),
    ("Groups", "SilverStripe\\Security\\Group"),
    ("LinkTracking", "LinkTracking"),
    ("FileTracking", "FileTracking"),
    ("Members", "SilverStripe\\Security\\Member"),
    ("Roles", "SilverStripe\\Security\\PermissionRole"),
];

#[derive(Clone)]
/// `GroupCsvBulkLoader`: a CsvBulkLoader for groups.
pub struct GroupCsvBulkLoader {
    /// The underlying CSV bulk loader.
    pub csv: CsvBulkLoader,
}

impl GroupCsvBulkLoader {
    /// `GroupCsvBulkLoader::__construct($objectClass = null)`: defaults to Group.
    pub fn new(object_class: Option<&str>) -> GroupCsvBulkLoader {
        let mut csv = CsvBulkLoader::new(object_class.unwrap_or(group::CLASS));
        csv.duplicate_checks = vec![("ID".into(), DuplicateCheck::Field("ID".into())), ("Code".into(), DuplicateCheck::Field("Code".into()))];
        csv.spec_db = group::SPEC.db;
        csv.spec_labels = LABELS;
        csv.spec_relations = RELATIONS.to_vec();
        GroupCsvBulkLoader { csv }
    }
}

impl BulkLoader for GroupCsvBulkLoader {
    fn settings(&self) -> &BulkLoaderSettings {
        &self.csv.bulk
    }
    fn settings_mut(&mut self) -> &mut BulkLoaderSettings {
        &mut self.csv.bulk
    }
    fn process_all(&self, ds: &DataStore, t: &Translator, filepath: &str, data: &[u8], preview: bool) -> Result<(BulkLoaderResult, String), LoaderError> {
        self.csv.process_all_with(self, ds, t, filepath, data, preview)
    }

    /// GroupCsvBulkLoader::processRecord()
    fn process_record(&self, ds: &DataStore, t: &Translator, record: &[(String, PhpValue)], results: &mut BulkLoaderResult, preview: bool) -> Result<i64, LoaderError> {
        // We match by 'Code', the ID property is confusing the importer
        let record: Vec<(String, PhpValue)> = record.iter().filter(|(k, _)| k != "ID").cloned().collect();
        let obj_id = self.csv.process_record_base(ds, t, &record, results, preview)?;
        let get = |name: &str| record.iter().find(|(k, _)| k == name).map(|(_, v)| v.clone()).unwrap_or(PhpValue::Null);
        let Some(mut g) = DataList::create(&self.csv.bulk.object_class).set_use_cache(true).by_id(ds, obj_id)? else { return Ok(obj_id) };
        // set group hierarchies
        let parent_code = get("ParentCode");
        if parent_code.truthy() {
            let parent_group_ids: Vec<i64> =
                DataList::create(group::CLASS).set_use_cache(true).filter("Code", parent_code).without_sort().column(ds, "ID")?.iter().map(PhpValue::to_int).collect();
            if let Some(parent_id) = parent_group_ids.first() {
                g.set(ds, "ParentID", PhpValue::Int(*parent_id));
                g.write(ds)?;
            }
        }
        // set permission codes - these are all additive, meaning existing permissions arent cleared.
        let codes = get("PermissionCodes");
        if codes.truthy() {
            for code in codes.to_php_string().split(',') {
                let found = DataList::create(permission::CLASS)
                    .set_use_cache(true)
                    .filter("Code", PhpValue::Str(code.into()))
                    .filter("GroupID", PhpValue::Int(g.id()))
                    .first(ds)?;
                let mut p = match found {
                    Some(p) => p,
                    None => {
                        let mut p = DataObject::create(ds, permission::CLASS);
                        p.set_field("Code", PhpValue::Str(code.into()));
                        p.write(ds)?;
                        p
                    }
                };
                // HasManyList::add()
                p.set_field("GroupID", PhpValue::Int(g.id()));
                p.write(ds)?;
            }
        }
        Ok(obj_id)
    }

    fn get_import_spec(&self, t: &Translator) -> ImportSpec {
        self.csv.import_spec(t)
    }
}
