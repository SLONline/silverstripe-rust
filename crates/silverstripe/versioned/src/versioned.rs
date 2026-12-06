//! `SilverStripe\Versioned\Versioned` (versioned/src/Versioned.php) – stage choice from the request, and the Versioned
//! DataObject extension: `Version` on the base table, `{table}_Versions` rows on every write,
//! `{table}_Live` for staged classes, publish / unpublish / archive and the stage-aware reads.

use framework::orm::queries::sql_select::SQLSelect;
use framework::control::request::HttpRequest;
use framework::security::Member;

use crate::reading_mode::ReadingMode;
use crate::Stage;

/// Versioned.non_live_permissions
pub const NON_LIVE_PERMISSIONS: &[&str] = &["CMS_ACCESS_LeftAndMain", "CMS_ACCESS_CMSMain", "VIEW_DRAFT_CONTENT", "CAN_DEV_BUILD"];

/// `$_GET` value that PHP treats as set (non-empty, not "0")
fn var<'a>(vars: &'a [(String, String)], k: &str) -> Option<&'a str> {
    vars.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str()).filter(|v| !v.is_empty() && *v != "0")
}

/// Versioned::can_choose_site_stage(): reading anything but the live stage needs a permission
pub fn can_choose_site_stage(req: &HttpRequest, member: Option<&Member>) -> bool {
    let vars = req.get_vars();
    let modifying = !(var(&vars, "stage").is_none_or(|s| s == "Live") && var(&vars, "archiveDate").is_none());
    !modifying || member.is_some_and(|m| m.check(NON_LIVE_PERMISSIONS))
}

/// Versioned::choose_site_stage(): the reading mode of the request (ReadingMode::fromQueryString(), else
/// the default reading mode `Stage.Live`) as the stage to read and the archive mode (`Archive.<date>.<stage>`)
pub fn reading_mode(req: &HttpRequest) -> (Stage, Option<framework::orm::versioned_archive::ArchiveMode>) {
    let mode = ReadingMode::from_query_string(&req.get_vars()).unwrap_or_else(|| DEFAULT_READING_MODE.to_string());
    match current_archived_date(&mode) {
        Some(date) => {
            let stage = Stage::from_name(&current_archived_stage(&mode)).unwrap_or(Stage::Draft);
            (stage, Some(framework::orm::versioned_archive::ArchiveMode { date, stage }))
        }
        None => (get_stage(&mode).and_then(|s| Stage::from_name(&s)).unwrap_or(Stage::Live), None),
    }
}

/// Versioned.default_reading_mode (`Stage.` . Versioned::LIVE)
pub const DEFAULT_READING_MODE: &str = "Stage.Live";

/// Versioned::get_stage() of a reading mode
pub fn get_stage(mode: &str) -> Option<String> {
    let parts: Vec<&str> = mode.split('.').collect();
    (parts[0] == "Stage").then(|| parts.get(1).copied().unwrap_or_default().to_string())
}

/// Versioned::current_archived_date() of a reading mode
pub fn current_archived_date(mode: &str) -> Option<String> {
    let parts: Vec<&str> = mode.split('.').collect();
    (parts[0] == "Archive").then(|| parts.get(1).copied().unwrap_or_default().to_string())
}

/// Versioned::current_archived_stage() of a reading mode
pub fn current_archived_stage(mode: &str) -> String {
    let parts: Vec<&str> = mode.split('.').collect();
    if parts.len() == 3 && parts[0] == "Archive" {
        parts[2].to_string()
    } else {
        crate::reading_mode::DRAFT.to_string()
    }
}

/// the stage of ReadingMode::fromQueryString() (see reading_mode())
pub fn choose_site_stage(req: &HttpRequest) -> Stage {
    reading_mode(req).0
}

/// Versioned::choose_site_stage(): the `bypassStaticCache` cookie to set (Some("1")) or expire (Some(""))
pub fn bypass_static_cache_cookie(req: &HttpRequest, stage: Stage) -> Option<&'static str> {
    let bypass = req.cookie("bypassStaticCache").is_some_and(|c| !c.is_empty() && c != "0");
    match stage {
        Stage::Live if bypass => Some(""),
        Stage::Draft if !bypass => Some("1"),
        _ => None,
    }
}

// ----------------------------------------------------------------------------------------------
// The Versioned extension (write side)

use std::cell::RefCell;
use std::collections::HashMap;

use framework::orm::connect::database::{self, table_mut, Manipulation, TableManipulation};
use framework::orm::data_list::DataList;
use framework::orm::data_object::{DataObject, Extension, OrmError};
use framework::orm::data_object_schema::DataObjectSchema;
use framework::orm::field_type::db_field::set_field;
use framework::orm::{db_now, DataStore};
use framework::php_serialize::PhpValue;

/// The PHP class name of Versioned.
pub const CLASS: &str = "SilverStripe\\Versioned\\Versioned";
/// Versioned::MIGRATING_VERSION etc. – flags kept in the owner's record (as PHP does)
pub const MIGRATING_VERSION: &str = "MigratingVersion";
/// `Versioned::NEXT_WRITE_WITHOUT_VERSIONED`.
pub const NEXT_WRITE_WITHOUT_VERSIONED: &str = "NextWriteWithoutVersioned";
/// `Versioned::DELETE_WRITES_VERSION_DISABLED`.
pub const DELETE_WRITES_VERSION_DISABLED: &str = "DeleteWritesVersionDisabled";

/// Versioned::STAGEDVERSIONED / VERSIONED
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// `Versioned::STAGEDVERSIONED`: a draft and a live stage, with versions.
    Staged,
    /// `Versioned::VERSIONED`: versions only.
    Versioned,
}

/// `Versioned::class` applied with its constructor argument
pub struct Versioned {
    /// Staged or versions only.
    pub mode: Mode,
}

/// `Versioned::class` (staged)
pub static VERSIONED: Versioned = Versioned { mode: Mode::Staged };

thread_local! {
    /// Versioned::$deletedVersionData: base table rows fetched before a delete
    static DELETED_VERSION_DATA: RefCell<HashMap<(String, i64), Vec<(String, PhpValue)>>> = RefCell::new(HashMap::new());
}

/// Register the extension (`extensions: [Versioned::class]` resolves to it)
pub fn register() {
    use framework::orm::data_object_schema::{register_class, register_extension};
    register_extension(CLASS, &VERSIONED);
    // _config/versionedcache.yml: DataList extensions: [DataListExtension]
    framework::orm::data_list::register_prepopulate_caches_hook(crate::extensions::data_list_extension::DataListExtension::on_prepopulate_caches);
    register_class(&crate::change_set::SPEC, &crate::change_set::HOOKS);
    register_class(&crate::change_set_item::SPEC, &crate::change_set_item::HOOKS);
    framework::forms::form_scaffolder::register_field_labels(crate::change_set::CLASS, change_set_field_labels);
    framework::forms::default_form_factory::register_cms_fields(crate::change_set::CLASS, crate::change_set::ChangeSet::get_cms_fields);
    // _config/versionedgridfield.yml: GridFieldConfig_RelationEditor extensions
    framework::forms::form_scaffolder_relations::register_relation_editor_extension(
        crate::versioned_grid_field_archive_extension::VersionedGridFieldArchiveExtension::update_config,
    );
    // RecursivePublishableHandler::onAfterSave() (LeftAndMain) and VersionedGridFieldItemRequest::saveFormIntoRecord():
    // a record without Versioned is published recursively
    framework::forms::grid_field::grid_field_detail_form_item_request::register_on_after_save(
        crate::recursive_publishable_handler::RecursivePublishableHandler::on_after_save,
    );
}

/// ChangeSet::fieldLabels()
fn change_set_field_labels(e: &framework::view::Engine, labels: &mut Vec<(String, String)>) {
    use framework::forms::form_scaffolder_labels::set;
    let c = crate::change_set::CLASS;
    set(labels, "Name", e.translate(&format!("{c}.NAME"), "Name"));
    set(labels, "State", e.translate(&format!("{c}.STATE"), "State"));
    set(labels, "PublishDate", e.translate(&format!("{c}.PUBLISH_DATE"), "Publish date"));
    set(labels, "PublisherName", e.translate(&format!("{c}.PUBLISHER_NAME"), "Published by"));
}

fn field<'a>(fields: &'a [(String, PhpValue)], k: &str) -> Option<&'a PhpValue> {
    fields.iter().find(|(n, _)| n == k).map(|(_, v)| v)
}

fn unset(fields: &mut Vec<(String, PhpValue)>, k: &str) {
    fields.retain(|(n, _)| n != k);
}

fn first_value(rows: Vec<Vec<(String, PhpValue)>>) -> PhpValue {
    rows.into_iter().next().and_then(|r| r.into_iter().next()).map(|(_, v)| v).unwrap_or(PhpValue::Null)
}

impl Versioned {
    /// hasStages()
    pub fn has_stages(&self) -> bool {
        self.mode == Mode::Staged
    }

    /// canBeVersioned(): a DataObject class with a table
    fn can_be_versioned(class: &str) -> bool {
        DataObjectSchema::spec(class).is_some() && DataObjectSchema::class_has_table(class)
    }

    /// hasVersionField(): only the base table has `Version`
    fn has_version_field(class: &str) -> bool {
        DataObjectSchema::base_data_class(class) == class
    }

    /// stageTable()
    pub fn stage_table_of(&self, table: &str, stage: Stage) -> String {
        if self.has_stages() && stage == Stage::Live {
            format!("{table}_Live")
        } else {
            table.to_string()
        }
    }

    /// augmentWriteVersioned(): queue the `{table}_Versions` insert for one table of the write
    fn augment_write_versioned(
        ds: &DataStore,
        manipulation: &mut Manipulation,
        class: &str,
        table: &str,
        record_id: i64,
        stages: &[Stage],
        is_delete: bool,
    ) -> Result<(), OrmError> {
        let base_class = DataObjectSchema::base_data_class(class);
        let base_table = DataObjectSchema::table_name(&base_class);
        // Set up a new entry in (table)_Versions
        let mut fields: Vec<(String, PhpValue)> =
            manipulation.iter().find(|t| t.table == table).map(|t| t.fields.clone()).unwrap_or_default();
        // Add any extra, unchanged fields to the version record.
        let deleted = if is_delete {
            DELETED_VERSION_DATA.with(|d| d.borrow().get(&(table.to_string(), record_id)).cloned())
        } else {
            None
        };
        let data = match deleted {
            Some(d) => Some(d),
            None => ds
                .prepared(&format!("SELECT * FROM \"{table}\" WHERE \"ID\" = ?"), &[PhpValue::Int(record_id)])?
                .into_iter()
                .next(),
        };
        if let Some(data) = data {
            let db_fields = DataObjectSchema::database_fields_uninherited(class);
            for (k, v) in data {
                if db_fields.iter().any(|(n, _)| *n == k) && field(&fields, &k).is_none() {
                    fields.push((k, v));
                }
            }
        }
        // Ensure that the ID is instead written to the RecordID field
        set_field(&mut fields, "RecordID", PhpValue::Int(record_id));
        unset(&mut fields, "ID");
        // Generate next version ID to use
        let mut next_version = PhpValue::Int(0);
        if record_id != 0 {
            next_version = first_value(ds.prepared(
                &format!("SELECT MAX(\"Version\") + 1 FROM \"{base_table}_Versions\" WHERE \"RecordID\" = ?"),
                &[PhpValue::Int(record_id)],
            )?);
        }
        if !next_version.truthy() {
            next_version = PhpValue::Int(1);
        }
        if class == base_class {
            // Write AuthorID for baseclass
            let user_id = ds.viewer.as_ref().map(|m| m.id).unwrap_or(0);
            let was_published = stages.contains(&Stage::Live) as i64;
            let was_draft = stages.contains(&Stage::Draft) as i64;
            set_field(&mut fields, "AuthorID", PhpValue::Int(user_id));
            set_field(&mut fields, "PublisherID", PhpValue::Int(if was_published != 0 { user_id } else { 0 }));
            set_field(&mut fields, "WasPublished", PhpValue::Int(was_published));
            set_field(&mut fields, "WasDraft", PhpValue::Int(was_draft));
            set_field(&mut fields, "WasDeleted", PhpValue::Int(is_delete as i64));
            // Update main table version if not previously known
            if let Some(t) = manipulation.iter_mut().find(|t| t.table == table) {
                if !t.fields.is_empty() {
                    set_field(&mut t.fields, "Version", next_version.clone());
                }
            }
        }
        // Update _Versions table manipulation
        set_field(&mut fields, "Version", next_version);
        let t = table_mut(manipulation, &format!("{table}_Versions"));
        *t = TableManipulation { table: t.table.clone(), command: "insert".into(), fields, id: None, class: class.into(), ..Default::default() };
        Ok(())
    }

    /// augmentWriteStaged(): when writing Live, write `{table}_Live` as well as `{table}`
    fn augment_write_staged(&self, ds: &DataStore, manipulation: &mut Manipulation, table: &str, record_id: i64) -> Result<(), OrmError> {
        let Some(t) = manipulation.iter().find(|t| t.table == table).cloned() else { return Ok(()) };
        // If the record has already been inserted in the (table), get rid of it.
        if t.command == "insert" {
            ds.prepared_exec(&format!("DELETE FROM \"{table}\" WHERE \"ID\" = ?"), &[PhpValue::Int(record_id)])?;
        }
        let new_table = self.stage_table_of(table, ds.get_stage());
        let n = table_mut(manipulation, &new_table);
        *n = TableManipulation { table: new_table, ..t };
        Ok(())
    }

    /// createDeletedVersion(): a `WasDeleted` version for the given stages
    fn create_deleted_version(ds: &DataStore, owner: &mut DataObject, stages: &[Stage]) -> Result<(), OrmError> {
        // Skip if suppressed by parent delete
        if !get_delete_writes_version(owner) {
            return Ok(());
        }
        let base_table = owner.base_table();
        let now = db_now();
        let created = owner.get_field("Created");
        let mut m: Manipulation = vec![TableManipulation {
            table: base_table.clone(),
            command: String::new(),
            fields: vec![
                ("ID".into(), owner.get_field("ID")),
                ("LastEdited".into(), PhpValue::Str(now.clone())),
                ("Created".into(), if created.truthy() { created } else { PhpValue::Str(now) }),
                ("ClassName".into(), owner.get_field("ClassName")),
            ],
            id: None,
            class: String::new(),
            ..Default::default()
        }];
        Self::augment_write_versioned(ds, &mut m, &owner.base_class(), &base_table, owner.id(), stages, true)?;
        m.retain(|t| t.table != base_table);
        database::manipulate(ds, &m)?;
        let version = m.iter().find(|t| t.table == format!("{base_table}_Versions")).and_then(|t| field(&t.fields, "Version").cloned());
        owner.set(ds, "Version", version.unwrap_or(PhpValue::Null));
        Ok(())
    }
}

impl Extension for Versioned {
    /// Versioned::onBeforeDuplicate(): the copy starts at version 0; with it RecursivePublishable's
    /// (applied to every DataObject, only owners have `owns`): without declared relations, the owned
    /// many_many / belongs_to / has_many relations are duplicated
    fn on_before_duplicate(&self, _ds: &DataStore, clone: &mut DataObject, original: &DataObject, _do_write: &mut bool, relations: &mut Option<Vec<String>>) {
        clone.set_field("Version", PhpValue::Int(0));
        // RecursivePublishable::onBeforeDuplicate(): declared (or forced off) relations are kept
        if relations.as_ref().is_none_or(|r| !r.is_empty()) {
            return;
        }
        let owns = crate::recursive_publishable::owns(original);
        let class = original.class();
        let mut out: Vec<String> = vec![];
        out.extend(owns.iter().filter(|r| DataObjectSchema::many_many_component_any(class, r).ok().flatten().is_some()).cloned());
        out.extend(owns.iter().filter(|r| DataObjectSchema::belongs_to_component(class, r, false).is_some()).cloned());
        out.extend(owns.iter().filter(|r| DataObjectSchema::has_many_component(class, r).is_some()).cloned());
        *relations = Some(out);
    }

    fn extra_db(&self, _class: &str) -> Vec<(String, String)> {
        vec![("Version".into(), "Int".into())]
    }

    /// augmentDatabase(): `{table}_Live` and `{table}_Versions`
    fn augment_database(&self, ds: &DataStore, class: &str, sm: &mut dyn framework::orm::connect::db_schema_manager::DBSchemaManager) {
        self.augment_database_tables(ds, class, sm);
    }

    fn stage_table(&self, table: &str, stage: Stage) -> Option<String> {
        (self.has_stages() && stage == Stage::Live).then(|| format!("{table}_Live"))
    }

    /// augmentSQL(): the query for the `Versioned.mode` query param
    /// augmentDataQueryCreation(): the reading mode as data query params (ReadingMode::toDataQueryParams())
    fn augment_data_query_creation(&self, params: &mut Vec<(String, String)>, stage: Stage) {
        params.push(("Versioned.mode".into(), "stage".into()));
        params.push(("Versioned.stage".into(), stage.name().into()));
    }

    fn augment_sql(&self, query: &mut SQLSelect, params: &[(String, String)], class: &str) -> Result<(), OrmError> {
        let param = |k: &str| params.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str());
        let Some(mode) = param("Versioned.mode").filter(|m| !m.is_empty()) else { return Ok(()) };
        let q = VersionedQuery { versioned: self, class, stage: param("Versioned.stage") };
        match mode {
            "stage" => q.augment_sql_stage(query),
            "stage_unique" => q.augment_sql_stage_unique(query),
            "archive_only" => q.augment_sql_versioned_archive_only(query),
            "removed_from_draft" => q.augment_sql_versioned_removed_from_draft(query),
            "latest_versions" => q.augment_sql_versioned_latest_inner(query, true),
            "all_versions" => {
                q.augment_sql_versioned(query, false);
                query.add_order_by(&format!("\"{}_Versions\".\"Version\"", q.base_table()), None);
                Ok(())
            }
            _ => Err(OrmError { class: "InvalidArgumentException", message: format!("Bad value for query parameter Versioned.mode: {mode}"), result: None }),
        }
    }

    /// augmentWrite()
    fn augment_write(&self, ds: &DataStore, owner: &mut DataObject, manipulation: &mut Manipulation) -> Result<(), OrmError> {
        // get Version number from base data table on write
        let mut version: Option<PhpValue> = None;
        let base_table = owner.base_table();
        let migrating = owner.get_field(MIGRATING_VERSION);
        if let Some(t) = manipulation.iter_mut().find(|t| t.table == base_table && !t.fields.is_empty()) {
            if migrating.truthy() {
                set_field(&mut t.fields, "Version", migrating.clone());
            }
            version = field(&t.fields, "Version").cloned();
        }
        // Update all tables
        let mut this_version: Option<PhpValue> = None;
        let tables: Vec<String> = manipulation.iter().map(|t| t.table.clone()).collect();
        for table in tables {
            let Some(t) = manipulation.iter().find(|t| t.table == table) else { continue };
            // Make sure that the augmented write is being applied to a table that can be versioned
            let class = t.class.clone();
            if class.is_empty() || !Self::can_be_versioned(&class) {
                manipulation.retain(|t| t.table != table);
                continue;
            }
            // Get ID field
            let id = match t.id {
                Some(id) if id != 0 => id,
                _ => field(&t.fields, "ID").map(|v| v.to_int()).unwrap_or(0),
            };
            if id == 0 {
                return Err(OrmError::logic(format!("Couldn't find ID in {table}")));
            }
            if version.as_ref().is_some_and(|v| v.to_float() < 0.0) || owner.get_field(NEXT_WRITE_WITHOUT_VERSIONED).truthy() {
                // Putting a Version of -1 is a signal to leave the version table alone
                if let Some(t) = manipulation.iter_mut().find(|t| t.table == table) {
                    unset(&mut t.fields, "Version");
                }
            } else {
                // All writes are to draft, only live affect both
                let stages: &[Stage] = if !self.has_stages() || ds.get_stage() == Stage::Live {
                    &[Stage::Draft, Stage::Live]
                } else {
                    &[Stage::Draft]
                };
                Self::augment_write_versioned(ds, manipulation, &class, &table, id, stages, false)?;
            }
            let t = manipulation.iter_mut().find(|t| t.table == table).expect("table");
            // Remove "Version" column from subclasses of baseDataClass
            if !Self::has_version_field(&class) {
                unset(&mut t.fields, "Version");
            }
            // Grab a version number - it should be the same across all tables.
            if let Some(v) = field(&t.fields, "Version") {
                this_version = Some(v.clone());
            }
            // If we're editing Live, then write to (table)_Live as well as (table)
            if self.has_stages() && ds.get_stage() == Stage::Live {
                self.augment_write_staged(ds, manipulation, &table, id)?;
            }
        }
        // Clear the migration flag
        if migrating.truthy() {
            owner.set_field(MIGRATING_VERSION, PhpValue::Null);
        }
        // Add the new version # back into the data object, for accessing after this write
        if let Some(v) = this_version {
            owner.set(ds, "Version", PhpValue::Str(v.to_php_string().replace('\'', "")));
        }
        Ok(())
    }

    fn on_after_write(&self, ds: &DataStore, owner: &mut DataObject) -> Result<(), OrmError> {
        owner.set_field(NEXT_WRITE_WITHOUT_VERSIONED, PhpValue::Bool(false));
        // DataObject::write() → flushCache() → Versioned::onFlushCache()
        crate::traits::version_number_cache_trait::VersionNumberCache::reset(ds);
        // RecursivePublishable::onAfterWrite() (DataObject extension; here for the versioned classes, whose
        // writes are the ones that change a stage comparison)
        crate::recursive_stages_service::RecursiveStagesService::reset(ds);
        Ok(())
    }

    fn on_after_skipped_write(&self, _ds: &DataStore, owner: &mut DataObject) {
        owner.set_field(MIGRATING_VERSION, PhpValue::Null);
    }

    fn on_before_delete(&self, ds: &DataStore, owner: &mut DataObject) -> Result<(), OrmError> {
        // Skip if suppressed by parent delete
        if !get_delete_writes_version(owner) {
            return Ok(());
        }
        // Pre-fetch data that will be used in augmentWriteVersioned()
        let base_table = owner.base_table();
        let id = owner.id();
        let row = ds.prepared(&format!("SELECT * FROM \"{base_table}\" WHERE \"ID\" = ?"), &[PhpValue::Int(id)])?.into_iter().next();
        DELETED_VERSION_DATA.with(|d| match row {
            Some(r) => {
                d.borrow_mut().insert((base_table, id), r);
            }
            None => {
                d.borrow_mut().remove(&(base_table, id));
            }
        });
        Ok(())
    }

    fn on_after_delete(&self, ds: &DataStore, owner: &mut DataObject) -> Result<(), OrmError> {
        // Create deleted record for current stage
        Self::create_deleted_version(ds, owner, &[ds.get_stage()])?;
        // Remove pre-delete data.
        let key = (owner.base_table(), owner.id());
        DELETED_VERSION_DATA.with(|d| d.borrow_mut().remove(&key));
        // DataObject::delete() → flushCache() → Versioned::onFlushCache()
        crate::traits::version_number_cache_trait::VersionNumberCache::reset(ds);
        // RecursivePublishable::onAfterDelete()
        crate::recursive_stages_service::RecursiveStagesService::reset(ds);
        Ok(())
    }
}

/// The Versioned extension instance applied to a class (None if the class isn't versioned)
pub fn versioned_of(class: &str) -> Option<&'static Versioned> {
    DataObjectSchema::has_extension(class, CLASS).then_some(&VERSIONED)
}

/// getDeleteWritesVersion()
pub fn get_delete_writes_version(owner: &DataObject) -> bool {
    !owner.get_field(DELETE_WRITES_VERSION_DISABLED).truthy()
}

/// setDeleteWritesVersion()
pub fn set_delete_writes_version(owner: &mut DataObject, flag: bool) {
    owner.set_field(DELETE_WRITES_VERSION_DISABLED, PhpValue::Bool(!flag));
}

/// setNextWriteWithoutVersion()
pub fn set_next_write_without_version(owner: &mut DataObject, flag: bool) {
    owner.set_field(NEXT_WRITE_WITHOUT_VERSIONED, PhpValue::Bool(flag));
}

/// suppressDeletedVersion()
fn suppress_deleted_version<R>(owner: &mut DataObject, f: impl FnOnce(&mut DataObject) -> R) -> R {
    let original = get_delete_writes_version(owner);
    set_delete_writes_version(owner, false);
    let r = f(owner);
    set_delete_writes_version(owner, original);
    r
}

/// Versioned::get_versionnumber_by_stage($class, $stage, $id): the version of a record on a stage (cached for
/// the request; a write or delete of a versioned record flushes the cache)
pub fn get_versionnumber_by_stage(ds: &DataStore, class: &str, stage: Stage, id: i64) -> Result<Option<i64>, OrmError> {
    determine_version_number_by_stage(ds, class, stage, id, true)
}

/// get_versionnumber_by_stage($class, $stage, $id, false): without the cache
pub fn get_versionnumber_by_stage_uncached(ds: &DataStore, class: &str, stage: Stage, id: i64) -> Result<Option<i64>, OrmError> {
    determine_version_number_by_stage(ds, class, stage, id, false)
}

/// determineVersionNumberByStage()
fn determine_version_number_by_stage(ds: &DataStore, class: &str, stage: Stage, id: i64, cache: bool) -> Result<Option<i64>, OrmError> {
    use crate::traits::version_number_cache_trait::VersionNumberCache;
    let base_class = DataObjectSchema::base_data_class(class);
    let mut table = DataObjectSchema::table_name(&base_class);
    if stage == Stage::Live {
        table.push_str("_Live");
    }
    // cached call
    if cache {
        if let Some(v) = VersionNumberCache::lookup(ds, &base_class, stage, id) {
            return Ok(v);
        }
    }
    // get version as performance-optimized SQL query
    let v = first_value(ds.prepared(&format!("SELECT \"Version\" FROM \"{table}\" WHERE \"ID\" = ?"), &[PhpValue::Int(id)])?);
    let version = v.truthy().then(|| v.to_int());
    // cache value (if required)
    if cache {
        VersionNumberCache::store(ds, &base_class, stage, id, version);
    }
    Ok(version)
}

/// isPublished()
pub fn is_published(ds: &DataStore, owner: &DataObject) -> Result<bool, OrmError> {
    let id = if owner.id() != 0 { owner.id() } else { owner.get_field("OldID").to_int() };
    if id == 0 {
        return Ok(false);
    }
    let staged = versioned_of(owner.class()).is_some_and(|v| v.has_stages());
    let stage = if staged { Stage::Live } else { Stage::Draft };
    Ok(get_versionnumber_by_stage(ds, owner.class(), stage, id)?.is_some())
}

/// `$this->owner->ID ?: $this->owner->OldID`
fn id_or_old_id(owner: &DataObject) -> i64 {
    if owner.id() != 0 {
        owner.id()
    } else {
        owner.get_field("OldID").to_int()
    }
}

fn has_stages_of(owner: &DataObject) -> bool {
    versioned_of(owner.class()).is_some_and(|v| v.has_stages())
}

/// isOnDraft(): the record is in the draft table
pub fn is_on_draft(ds: &DataStore, owner: &DataObject) -> Result<bool, OrmError> {
    let id = id_or_old_id(owner);
    if id == 0 {
        return Ok(false);
    }
    Ok(get_versionnumber_by_stage(ds, owner.class(), Stage::Draft, id)?.is_some())
}

/// isArchived(): saved once, but neither on draft nor published
pub fn is_archived(ds: &DataStore, owner: &DataObject) -> Result<bool, OrmError> {
    Ok(id_or_old_id(owner) != 0 && !is_on_draft(ds, owner)? && !is_published(ds, owner)?)
}

/// isOnLiveOnly()
pub fn is_on_live_only(ds: &DataStore, owner: &DataObject) -> Result<bool, OrmError> {
    Ok(is_published(ds, owner)? && !is_on_draft(ds, owner)?)
}

/// isOnDraftOnly()
pub fn is_on_draft_only(ds: &DataStore, owner: &DataObject) -> Result<bool, OrmError> {
    Ok(is_on_draft(ds, owner)? && !is_published(ds, owner)?)
}

/// isModifiedOnDraft()
pub fn is_modified_on_draft(ds: &DataStore, owner: &DataObject) -> Result<bool, OrmError> {
    Ok(is_on_draft(ds, owner)? && stages_differ(ds, owner)?)
}

/// stagesDiffer(): the draft and live version numbers differ (staged classes only)
pub fn stages_differ(ds: &DataStore, owner: &DataObject) -> Result<bool, OrmError> {
    let id = id_or_old_id(owner);
    if id == 0 || !has_stages_of(owner) {
        return Ok(false);
    }
    let draft = get_versionnumber_by_stage(ds, owner.class(), Stage::Draft, id)?;
    let live = get_versionnumber_by_stage(ds, owner.class(), Stage::Live, id)?;
    Ok(draft != live)
}

/// Permission::checkMember(null, $codes): the current user
fn current_user(ds: &DataStore) -> Option<&Member> {
    ds.viewer.as_deref()
}

/// canPublish(): ADMIN, else the class's canPublish() (canEdit() by default)
pub fn can_publish(ds: &DataStore, owner: &DataObject) -> bool {
    crate::permissions::of(owner.class()).can_publish(ds, owner)
}

/// canUnpublish(): ADMIN, else the class's canUnpublish() (canPublish() by default)
pub fn can_unpublish(ds: &DataStore, owner: &DataObject) -> bool {
    crate::permissions::of(owner.class()).can_unpublish(ds, owner)
}

/// Versioned::canDelete($member) (extension vote): false for a published record the member can't unpublish,
/// else None (no opinion)
pub fn can_delete(ds: &DataStore, owner: &DataObject) -> Result<Option<bool>, OrmError> {
    // If the user isn't allowed to unpublish, they're definitely not allowed to archive live content.
    if has_stages_of(owner) && is_published(ds, owner)? && !can_unpublish(ds, owner) {
        return Ok(Some(false));
    }
    Ok(None)
}

/// canRevertToLive($member): only a published record; ADMIN, else canEdit()
pub fn can_revert_to_live(ds: &DataStore, owner: &DataObject) -> Result<bool, OrmError> {
    // Can't revert if not on live
    if !is_published(ds, owner)? {
        return Ok(false);
    }
    if current_user(ds).is_some_and(|m| m.has_permission(&["ADMIN"])) {
        return Ok(true);
    }
    // Default to canEdit
    Ok(crate::permissions::of(owner.class()).can_edit(ds, owner))
}

/// canRestoreToDraft($member): ADMIN, else canEdit()
pub fn can_restore_to_draft(ds: &DataStore, owner: &DataObject) -> bool {
    if current_user(ds).is_some_and(|m| m.has_permission(&["ADMIN"])) {
        return true;
    }
    crate::permissions::of(owner.class()).can_edit(ds, owner)
}

/// Versioned::$is_draft_site_secured (the draft site is never unsecured here)
pub fn get_draft_site_secured() -> bool {
    true
}

/// the reading mode of the record's source query: the reading mode of the store it was read with
fn source_reading_mode(ds: &DataStore) -> String {
    match ds.archive_mode() {
        Some(a) => format!("Archive.{}.{}", a.date, a.stage.name()),
        None => format!("Stage.{}", ds.get_stage().name()),
    }
}

/// canViewVersioned($member): a live record, a record without stages, the live version, synchronised stages,
/// else the canViewNonLive extensions or the class's non_live_permissions
pub fn can_view_versioned(ds: &DataStore, owner: &DataObject) -> Result<bool, OrmError> {
    // Bypass if site is unsecured
    if !get_draft_site_secured() {
        return Ok(true);
    }
    // Get reading mode from source query (or current mode)
    let params = ReadingMode::to_data_query_params(&source_reading_mode(ds)).ok().flatten().unwrap_or_default();
    let param = |k: &str| params.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str());
    // If this is the live record we can view it
    if param("Versioned.mode") == Some("stage") && param("Versioned.stage") == Some(crate::reading_mode::LIVE) {
        return Ok(true);
    }
    // Bypass if record doesn't have a live stage
    if !has_stages_of(owner) {
        return Ok(true);
    }
    // If we weren't definitely loaded from live, and we can't view non-live content, we need to
    // check to make sure this version is the live version and so can be viewed
    let latest = get_versionnumber_by_stage(ds, &owner.base_class(), Stage::Live, owner.id())?;
    // `$latestVersion == $owner->Version` (null == 0 / null)
    if PhpValue::from(latest).loose_eq(&owner.get_field("Version")) {
        // Even if this is loaded from a non-live stage, this is the live version
        return Ok(true);
    }
    // If stages are synchronised treat this as the live stage
    if !stages_differ(ds, owner)? {
        return Ok(true);
    }
    let methods = crate::permissions::of(owner.class());
    // Extend versioned behaviour
    if let Some(extended) = methods.can_view_non_live(ds, owner) {
        return Ok(extended);
    }
    // Fall back to default permission check
    Ok(current_user(ds).is_some_and(|m| m.check(methods.non_live_permissions())))
}

/// canViewStage($stage, $member): canView() of the record as read in the stage (false when it isn't there)
pub fn can_view_stage(
    ds: &DataStore,
    owner: &DataObject,
    stage: Stage,
    can_view: &dyn Fn(&DataStore, &DataObject) -> bool,
) -> Result<bool, OrmError> {
    ds.with_versioned_mode(|| {
        ds.set_stage(stage);
        let version_from_stage = DataList::create(&owner.base_class()).by_id(ds, owner.id())?;
        Ok(version_from_stage.is_some_and(|v| can_view(ds, &v)))
    })
}

/// stagesDifferRecursive(): through the RecursiveStagesInterface service
pub fn stages_differ_recursive(ds: &DataStore, owner: &DataObject) -> Result<bool, OrmError> {
    use crate::recursive_stages_interface::RecursiveStagesInterface;
    crate::recursive_stages_service::service(ds).stages_differ_recursive(ds, owner)
}

/// compareVersions($from, $to): DataDifferencer::diffedData() of two versions of the record
pub fn compare_versions(ds: &DataStore, owner: &DataObject, from: i64, to: i64) -> Result<crate::data_differencer::DiffedData, OrmError> {
    let base_class = owner.base_class();
    let from_record = get_version(ds, &base_class, owner.id(), from)?;
    let to_record = get_version(ds, &base_class, owner.id(), to)?;
    crate::data_differencer::DataDifferencer::new(from_record, to_record).diffed_data(ds)
}

/// `$versionNumber == $this->owner->Version` (PHP loose comparison of int|null)
fn version_matches(number: Option<i64>, owner: &DataObject) -> bool {
    number.map(PhpValue::Int).unwrap_or(PhpValue::Null).loose_eq(&owner.get_field("Version"))
}

/// isLatestVersion(): the owner is the latest version in `_Versions`
pub fn is_latest_version(ds: &DataStore, owner: &DataObject) -> Result<bool, OrmError> {
    if !owner.is_in_db() {
        return Ok(false);
    }
    let latest = get_latest_version(ds, &owner.base_class(), owner.id())?;
    Ok(version_matches(latest.map(|l| l.get_field("Version").to_int()), owner))
}

/// isLiveVersion(): the owner is the published version
pub fn is_live_version(ds: &DataStore, owner: &DataObject) -> Result<bool, OrmError> {
    let id = id_or_old_id(owner);
    if id == 0 || !is_published(ds, owner)? {
        return Ok(false);
    }
    let stage = if has_stages_of(owner) { Stage::Live } else { Stage::Draft };
    Ok(version_matches(get_versionnumber_by_stage(ds, owner.class(), stage, id)?, owner))
}

/// isLatestDraftVersion(): the owner is the version on draft
pub fn is_latest_draft_version(ds: &DataStore, owner: &DataObject) -> Result<bool, OrmError> {
    let id = id_or_old_id(owner);
    if id == 0 || !is_on_draft(ds, owner)? {
        return Ok(false);
    }
    Ok(version_matches(get_versionnumber_by_stage(ds, owner.class(), Stage::Draft, id)?, owner))
}

/// Versioned::get_by_stage($class, $stage)
pub fn get_by_stage(class: &str, stage: Stage) -> DataList {
    DataList::create(class).in_stage(stage)
}

/// Versioned::updateListToAlsoIncludeStage(): the list reads `stage`
pub fn update_list_to_also_include_stage(list: DataList, stage: Stage) -> DataList {
    list.set_data_query_param("Versioned.mode", "stage").set_data_query_param("Versioned.stage", stage.name())
}

/// Versioned::updateListToAlsoIncludeDeleted(): the latest version of every record, archived too
pub fn update_list_to_also_include_deleted(list: DataList) -> DataList {
    list.set_data_query_param("Versioned.mode", "latest_versions")
}

/// Versioned::updateListToOnlyIncludeArchived(): only records neither on draft nor live
pub fn update_list_to_only_include_archived(list: DataList) -> DataList {
    list.set_data_query_param("Versioned.mode", "archive_only")
}

/// writeToStage()
pub fn write_to_stage(ds: &DataStore, owner: &mut DataObject, stage: Stage) -> Result<i64, OrmError> {
    ds.with_versioned_mode(|| {
        // Lazy load and reset version in current stage prior to resetting write stage
        owner.force_change();
        owner.set(ds, "Version", PhpValue::Null);
        // Migrate stage prior to write
        ds.set_stage(stage);
        owner.invoke_with_extensions(ds, "onBeforeWriteToStage")?;
        let r = owner.write(ds);
        owner.invoke_with_extensions(ds, "onAfterWriteToStage")?;
        r
    })
}

/// publishSingle()
pub fn publish_single(ds: &DataStore, owner: &mut DataObject) -> Result<bool, OrmError> {
    // get the last published version (only passed to the hooks in PHP)
    if is_published(ds, owner)? {
        get_by_stage(&owner.base_class(), Stage::Live).by_id(ds, owner.id())?;
    }
    owner.invoke_with_extensions(ds, "onBeforePublish")?;
    write_to_stage(ds, owner, Stage::Live)?;
    owner.invoke_with_extensions(ds, "onAfterPublish")?;
    Ok(true)
}

/// doUnpublish()
pub fn do_unpublish(ds: &DataStore, owner: &mut DataObject) -> Result<bool, OrmError> {
    // Skip if this record isn't saved
    if !owner.is_in_db() {
        return Ok(false);
    }
    // Skip if this record isn't on live
    if !is_published(ds, owner)? {
        return Ok(false);
    }
    owner.invoke_with_extensions(ds, "onBeforeUnpublish")?;
    // Modify in isolated mode
    ds.with_versioned_mode(|| -> Result<(), OrmError> {
        ds.set_stage(Stage::Live);
        // Re-fetch the current DataObject to ensure we have data from the LIVE stage
        let Some(mut obj) = DataList::create(owner.class()).by_id(ds, owner.id())? else { return Ok(()) };
        set_delete_writes_version(&mut obj, get_delete_writes_version(owner));
        obj.delete(ds)
    })?;
    owner.invoke_with_extensions(ds, "onAfterUnpublish")?;
    Ok(true)
}

/// doArchive()
pub fn do_archive(ds: &DataStore, owner: &mut DataObject) -> Result<bool, OrmError> {
    owner.invoke_with_extensions(ds, "onBeforeArchive")?;
    crate::recursive_publishable::delete_from_change_sets(ds, owner)?;
    // Unpublish without creating deleted version
    suppress_deleted_version(owner, |o| do_unpublish(ds, o))?;
    // Create deleted version in both stages
    Versioned::create_deleted_version(ds, owner, &[Stage::Live, Stage::Draft])?;
    suppress_deleted_version(owner, |o| delete_from_stage(ds, o, Stage::Draft))?;
    owner.invoke_with_extensions(ds, "onAfterArchive")?;
    Ok(true)
}

/// doRevertToLive(): roll the draft back to the live record
pub fn do_revert_to_live(ds: &DataStore, owner: &mut DataObject) -> Result<bool, OrmError> {
    owner.invoke_with_extensions(ds, "onBeforeRevertToLive")?;
    crate::recursive_publishable::rollback_recursive(ds, owner, Some(VersionRef::Stage(Stage::Live)))?;
    owner.invoke_with_extensions(ds, "onAfterRevertToLive")?;
    Ok(true)
}

/// Versioned::get_latest_version($class, $id): the latest non-deleted version of a record
pub fn get_latest_version(ds: &DataStore, class: &str, id: i64) -> Result<Option<DataObject>, OrmError> {
    Ok(get_including_deleted_by_ids(ds, class, &[id], None)?.into_iter().next())
}

/// deleteFromStage(): delete a clone of the record in the given stage
pub fn delete_from_stage(ds: &DataStore, owner: &DataObject, stage: Stage) -> Result<(), OrmError> {
    ds.with_versioned_mode(|| {
        ds.set_stage(stage);
        let mut clone = owner.clone();
        clone.delete(ds)
    })?;
    // Fix the version number cache (in case you go delete from stage and then check ExistsOnLive)
    crate::traits::version_number_cache_trait::VersionNumberCache::forget(ds, &owner.base_class(), stage, owner.id());
    Ok(())
}

/// a version of a record: a stage or a version number (getAtVersion / copyVersionToStage / rollback)
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum VersionRef {
    /// The version on a stage.
    Stage(Stage),
    /// A version number.
    Number(i64),
}

impl From<Stage> for VersionRef {
    fn from(s: Stage) -> Self {
        VersionRef::Stage(s)
    }
}

/// getAtVersion($from): the record at a version number or in a stage (None: the record itself)
pub fn get_at_version(ds: &DataStore, owner: &DataObject, from: Option<VersionRef>) -> Result<Option<DataObject>, OrmError> {
    let id = if owner.id() != 0 { owner.id() } else { owner.get_field("OldID").to_int() };
    match from {
        // Null implies return current version
        None => Ok(Some(owner.clone())),
        // By version number
        Some(VersionRef::Number(n)) => get_version(ds, &owner.base_class(), id, n),
        // By stage
        Some(VersionRef::Stage(stage)) => get_by_stage(&owner.base_class(), stage).by_id(ds, id),
    }
}

/// copyVersionToStage($fromStage, $toStage)
pub fn copy_version_to_stage(ds: &DataStore, owner: &mut DataObject, from: impl Into<VersionRef>, to: Stage) -> Result<(), OrmError> {
    copy_version_to_stage_opt(ds, owner, Some(from.into()), to)
}

/// copyVersionToStage(null|$version|$stage, $toStage)
fn copy_version_to_stage_opt(ds: &DataStore, owner: &mut DataObject, from: Option<VersionRef>, to: Stage) -> Result<(), OrmError> {
    owner.invoke_with_extensions(ds, "onBeforeVersionedPublish")?;
    // Get at specific version
    let Some(mut obj) = get_at_version(ds, owner, from)? else {
        let from = match from {
            Some(VersionRef::Stage(s)) => s.name().to_string(),
            Some(VersionRef::Number(n)) => n.to_string(),
            None => String::new(),
        };
        return Err(OrmError::logic(format!("Can't find {}#{} in stage {from}", owner.base_class(), owner.id())));
    };
    write_to_stage(ds, &mut obj, to)?;
    owner.invoke_with_extensions(ds, "onAfterVersionedPublish")?;
    Ok(())
}

/// rollbackSingle($version): copy a version (or the live record, or the record itself) to draft
pub fn rollback_single(ds: &DataStore, owner: &mut DataObject, version: Option<VersionRef>) -> Result<(), OrmError> {
    if let Some(VersionRef::Stage(Stage::Draft)) = version {
        return Err(OrmError::logic("Invalid rollback source version Stage".to_string()));
    }
    owner.invoke_with_extensions(ds, "onBeforeRollbackSingle")?;
    copy_version_to_stage_opt(ds, owner, version, Stage::Draft)?;
    owner.invoke_with_extensions(ds, "onAfterRollbackSingle")?;
    Ok(())
}

/// Versioned::get_including_deleted($class)->byIDs($ids): the latest non-deleted version of each
/// record (Versioned.mode = latest_versions, archived records included), with the default sort
/// (`Sort` for SiteTree), read from the `_Versions` tables
pub fn get_including_deleted_by_ids(ds: &DataStore, class: &str, ids: &[i64], sort: Option<&str>) -> Result<Vec<DataObject>, OrmError> {
    if ids.is_empty() {
        return Ok(vec![]);
    }
    let base = format!("{}_Versions", DataObjectSchema::table_name(&DataObjectSchema::base_data_class(class)));
    let cond = format!("\"{base}\".\"RecordID\" IN ({})", vec!["?"; ids.len()].join(", "));
    let params: Vec<PhpValue> = ids.iter().map(|i| PhpValue::Int(*i)).collect();
    get_including_deleted_where(ds, class, &cond, params, sort)
}

/// Versioned::get_including_deleted($class)->where($cond): as `get_including_deleted_by_ids`, with a
/// condition on the `_Versions` tables (`"{Table}_Versions"."Field"`); a subclass query is limited to its
/// class and subclasses
pub fn get_including_deleted_where(
    ds: &DataStore,
    class: &str,
    cond: &str,
    params: Vec<PhpValue>,
    sort: Option<&str>,
) -> Result<Vec<DataObject>, OrmError> {
    select_versions(ds, class, &VersionedMode::LatestVersions, cond, params, sort)
}

/// The Versioned.mode query parameter of a query against the `_Versions` tables; it is kept on the
/// records (`mode_marker`) so that their relation lists inherit it (updateInheritableQueryParams)
#[derive(Clone, Debug, PartialEq)]
pub enum VersionedMode {
    /// latest_versions: the latest non-deleted version of each record (archived records included)
    LatestVersions,
    /// archive: the latest version of each record edited at or before `date` in `stage`
    Archive {
        /// The archive date.
        date: String,
        /// The stage read.
        stage: Stage,
    },
    /// version: one version number
    Version(i64),
}

/// record keys holding the Versioned.mode of a record read from the `_Versions` tables
pub const ARCHIVE_MODE: &str = "__Versioned.mode.archive";
/// The record key holding the version number of a `version` mode read.
pub const VERSION_MODE: &str = "__Versioned.mode.version";

/// the Versioned.mode a record was read with (None: stage)
pub fn mode_of(obj: &DataObject) -> Option<VersionedMode> {
    if framework::orm::many_many_through_list::is_latest_versions(obj) {
        return Some(VersionedMode::LatestVersions);
    }
    let a = obj.get_field(ARCHIVE_MODE);
    if !a.is_null() {
        let a = a.to_php_string();
        let (date, stage) = a.rsplit_once('|').unwrap_or((&a, "Stage"));
        let stage = if stage == "Live" { Stage::Live } else { Stage::Draft };
        return Some(VersionedMode::Archive { date: date.to_string(), stage });
    }
    let v = obj.get_field(VERSION_MODE);
    (!v.is_null()).then(|| VersionedMode::Version(v.to_int()))
}

/// updateInheritableQueryParams(): the mode relation lists of `obj` read with (all_versions and
/// version become archive at the date of the version, or the draft stage)
pub fn inherited_mode(ds: &DataStore, obj: &DataObject) -> Result<Option<VersionedMode>, OrmError> {
    match mode_of(obj) {
        Some(VersionedMode::Version(version)) => {
            let table = format!("{}_Versions", obj.base_table());
            let row = ds
                .prepared(
                    &format!("SELECT \"LastEdited\", \"WasPublished\" FROM \"{table}\" WHERE (\"{table}\".\"RecordID\" = ?) AND (\"{table}\".\"Version\" = ?)"),
                    &[PhpValue::Int(obj.id()), PhpValue::Int(version)],
                )
                .map_err(OrmError::db)?
                .into_iter()
                .next();
            Ok(row.map(|r| {
                let date = r.iter().find(|(k, _)| k == "LastEdited").map(|(_, v)| v.to_php_string()).unwrap_or_default();
                let published = r.iter().find(|(k, _)| k == "WasPublished").is_some_and(|(_, v)| v.truthy());
                VersionedMode::Archive { date, stage: if published { Stage::Live } else { Stage::Draft } }
            }))
        }
        m => Ok(m),
    }
}

/// a query against the `_Versions` tables of `class` in a Versioned.mode (augmentSQLVersioned + the mode's
/// filter), with `cond` on the `_Versions` tables; a subclass query is limited to its class and subclasses
pub fn select_versions(
    ds: &DataStore,
    class: &str,
    mode: &VersionedMode,
    cond: &str,
    mut params: Vec<PhpValue>,
    sort: Option<&str>,
) -> Result<Vec<DataObject>, OrmError> {
    let base_class = DataObjectSchema::base_data_class(class);
    let base = format!("{}_Versions", DataObjectSchema::table_name(&base_class));
    let tables = DataList::create(class).queried_tables_in(Stage::Draft);
    let mut sql = format!("SELECT \"{base}\".*");
    for t in tables.iter().skip(1) {
        sql.push_str(&format!(", \"{t}_Versions\".*"));
    }
    sql.push_str(&format!(" FROM \"{base}\""));
    for t in tables.iter().skip(1) {
        sql.push_str(&format!(
            " LEFT JOIN \"{t}_Versions\" ON \"{t}_Versions\".\"RecordID\" = \"{base}\".\"RecordID\" AND \"{t}_Versions\".\"Version\" = \"{base}\".\"Version\""
        ));
    }
    let mut all_params = vec![];
    let latest = |filter: &str| {
        format!(
            " INNER JOIN (SELECT \"RecordID\", MAX(\"Version\") AS \"LatestVersion\" FROM \"{base}\" WHERE {filter} GROUP BY \"RecordID\") AS \"{base}_Latest\" ON \"{base}_Latest\".\"RecordID\" = \"{base}\".\"RecordID\" AND \"{base}_Latest\".\"LatestVersion\" = \"{base}\".\"Version\""
        )
    };
    let marker: (&str, PhpValue) = match mode {
        VersionedMode::LatestVersions => {
            sql.push_str(&latest("\"WasDeleted\" = 0"));
            (framework::orm::many_many_through_list::LATEST_VERSIONS_MODE, PhpValue::Bool(true))
        }
        VersionedMode::Archive { date, stage } => {
            let staged = versioned_of(class).is_some_and(|v| v.has_stages());
            let column = if *stage == Stage::Live { "WasPublished" } else { "WasDraft" };
            let filter = if staged { format!("\"LastEdited\" <= ? AND \"{column}\" = 1") } else { "\"LastEdited\" <= ?".to_string() };
            sql.push_str(&latest(&filter));
            all_params.push(PhpValue::Str(date.clone()));
            let st = if *stage == Stage::Live { "Live" } else { "Stage" };
            (ARCHIVE_MODE, PhpValue::Str(format!("{date}|{st}")))
        }
        VersionedMode::Version(v) => (VERSION_MODE, PhpValue::Int(*v)),
    };
    sql.push_str(&format!(" WHERE \"{base}\".\"WasDeleted\" = 0 AND ({cond})"));
    if let VersionedMode::Version(v) = mode {
        sql.push_str(&format!(" AND \"{base}\".\"Version\" = ?"));
        params.push(PhpValue::Int(*v));
    }
    if base_class != class {
        let classes = DataObjectSchema::subclasses_for(class);
        sql.push_str(&format!(" AND \"{base}\".\"ClassName\" IN ({})", vec!["?"; classes.len()].join(", ")));
        params.extend(classes.into_iter().map(PhpValue::Str));
    }
    if let Some(s) = sort {
        sql.push_str(&format!(" ORDER BY \"{base}\".\"{s}\" ASC"));
    }
    all_params.extend(params);
    let rows = ds.prepared(&sql, &all_params).map_err(OrmError::db)?;
    Ok(rows
        .into_iter()
        .map(|row| {
            // the columns of the joined tables: a later NULL (no subclass row) keeps the earlier value
            let mut record: Vec<(String, PhpValue)> = vec![];
            for (k, v) in row {
                match record.iter_mut().find(|(n, _)| *n == k) {
                    Some(e) => {
                        if !matches!(v, PhpValue::Null) {
                            e.1 = v
                        }
                    }
                    None => record.push((k, v)),
                }
            }
            // the record ID as the row ID
            let rid = record.iter().find(|(k, _)| k == "RecordID").map(|(_, v)| v.clone()).unwrap_or(PhpValue::Int(0));
            match record.iter_mut().find(|(k, _)| k == "ID") {
                Some(e) => e.1 = rid,
                None => record.push(("ID".into(), rid)),
            }
            let cls = record.iter().find(|(k, _)| k == "ClassName").map(|(_, v)| v.to_php_string()).unwrap_or_else(|| class.to_string());
            record.push(("RecordClassName".into(), PhpValue::Str(cls.clone())));
            record.push((marker.0.into(), marker.1.clone()));
            DataObject::hydrated(&cls, record)
        })
        .collect())
}

/// Versioned::get_version($class, $id, $version)
pub fn get_version(ds: &DataStore, class: &str, id: i64, version: i64) -> Result<Option<DataObject>, OrmError> {
    let base_class = DataObjectSchema::base_data_class(class);
    let base = format!("{}_Versions", DataObjectSchema::table_name(&base_class));
    let found = select_versions(ds, &base_class, &VersionedMode::Version(version), &format!("\"{base}\".\"RecordID\" = ?"), vec![PhpValue::Int(id)], None)?;
    Ok(found.into_iter().next())
}

/// Versioned::get_all_versions($class, $id): every version (deleted ones too), ordered by Version
pub fn get_all_versions(ds: &DataStore, class: &str, id: i64) -> Result<Vec<DataObject>, OrmError> {
    versions_of(ds, class, id, |base| format!("\"{base}\".\"Version\" ASC"))
}

/// Versions(): the versions of the record (the base class with all its subclass tables), newest first, as
/// Versioned_Version
pub fn versions(ds: &DataStore, owner: &DataObject) -> Result<Vec<crate::versioned_version::VersionedVersion>, OrmError> {
    // When an object is not yet in the Database, we can't get its versions
    if !owner.is_in_db() {
        return Ok(vec![]);
    }
    let rows = versions_of(ds, &owner.base_class(), owner.id(), |base| format!("\"{base}\".\"LastEdited\" DESC, \"{base}\".\"Version\" DESC"))?;
    Ok(rows.into_iter().map(|o| crate::versioned_version::VersionedVersion::new(o.record().clone())).collect())
}

/// the `_Versions` rows of a record joined over the tables of `class`, in an ORDER BY of the base table
fn versions_of(ds: &DataStore, class: &str, id: i64, order: impl Fn(&str) -> String) -> Result<Vec<DataObject>, OrmError> {
    let base_class = DataObjectSchema::base_data_class(class);
    let base = format!("{}_Versions", DataObjectSchema::table_name(&base_class));
    let tables = DataList::create(class).queried_tables_in(Stage::Draft);
    let mut sql = format!("SELECT \"{base}\".*");
    for t in tables.iter().skip(1) {
        sql.push_str(&format!(", \"{t}_Versions\".*"));
    }
    sql.push_str(&format!(" FROM \"{base}\""));
    for t in tables.iter().skip(1) {
        sql.push_str(&format!(
            " LEFT JOIN \"{t}_Versions\" ON \"{t}_Versions\".\"RecordID\" = \"{base}\".\"RecordID\" AND \"{t}_Versions\".\"Version\" = \"{base}\".\"Version\""
        ));
    }
    sql.push_str(&format!(" WHERE \"{base}\".\"RecordID\" = ?"));
    let mut params = vec![PhpValue::Int(id)];
    if base_class != class {
        let classes = DataObjectSchema::subclasses_for(class);
        sql.push_str(&format!(" AND \"{base}\".\"ClassName\" IN ({})", vec!["?"; classes.len()].join(", ")));
        params.extend(classes.into_iter().map(PhpValue::Str));
    }
    sql.push_str(&format!(" ORDER BY {}", order(&base)));
    let rows = ds.prepared(&sql, &params).map_err(OrmError::db)?;
    Ok(rows
        .into_iter()
        .map(|row| {
            let mut record: Vec<(String, PhpValue)> = vec![];
            for (k, v) in row {
                match record.iter_mut().find(|(n, _)| *n == k) {
                    Some(e) => {
                        if !matches!(v, PhpValue::Null) {
                            e.1 = v
                        }
                    }
                    None => record.push((k, v)),
                }
            }
            let rid = record.iter().find(|(k, _)| k == "RecordID").map(|(_, v)| v.clone()).unwrap_or(PhpValue::Int(0));
            match record.iter_mut().find(|(k, _)| k == "ID") {
                Some(e) => e.1 = rid,
                None => record.push(("ID".into(), rid)),
            }
            let cls = record.iter().find(|(k, _)| k == "ClassName").map(|(_, v)| v.to_php_string()).unwrap_or_else(|| class.to_string());
            record.push(("RecordClassName".into(), PhpValue::Str(cls.clone())));
            DataObject::hydrated(&cls, record)
        })
        .collect())
}

/// Versioned.db_for_versions_table
const DB_FOR_VERSIONS_TABLE: &[(&str, &str)] = &[
    ("RecordID", "Int"),
    ("Version", "Int"),
    ("WasPublished", "Boolean"),
    ("WasDeleted", "Boolean"),
    ("WasDraft", "Boolean(1)"),
    ("AuthorID", "Int"),
    ("PublisherID", "Int"),
];

/// Versioned.indexes_for_versions_table
const INDEXES_FOR_VERSIONS_TABLE: &[(&str, &[&str])] = &[
    ("RecordID_Version", &["RecordID", "Version"]),
    ("RecordID", &["RecordID"]),
    ("Version", &["Version"]),
    ("AuthorID", &["AuthorID"]),
    ("PublisherID", &["PublisherID"]),
];

impl Versioned {
    /// augmentDatabase() (no versionableExtensions are configured: only the class's own table)
    fn augment_database_tables(
        &self,
        ds: &DataStore,
        class: &str,
        sm: &mut dyn framework::orm::connect::db_schema_manager::DBSchemaManager,
    ) {
        use framework::orm::connect::db_schema_manager::{require_table, IndexReq, IndexSpec};
        let base_table = DataObjectSchema::base_data_table(class);
        let class_table = DataObjectSchema::table_name(class);
        let is_root_class = DataObjectSchema::base_data_class(class) == class;
        let mut fields = DataObjectSchema::database_fields(class);
        fields.retain(|(n, _)| n != "ID");
        if !fields.is_empty() {
            let options = DataObjectSchema::hooks(class).and_then(|h| h.create_table_options()).map(|s| s.to_string());
            let indexes = DataObjectSchema::database_indexes(class, false);
            // Build _Live table
            if self.has_stages() {
                let live_table = self.stage_table_of(&class_table, Stage::Live);
                require_table(sm, &live_table, &fields, &indexes, false, options.clone());
            }
            // Unique indexes will not work on versioned tables, so we'll convert them to standard indexes
            let non_unique: Vec<(String, IndexReq)> = indexes
                .into_iter()
                .map(|(n, i)| match i {
                    IndexReq::Spec(mut s) => {
                        if s.ty == "unique" {
                            s.ty = "index".into();
                        }
                        (n, IndexReq::Spec(s))
                    }
                    f => (n, f),
                })
                .collect();
            let merge = |mut base: Vec<(String, String)>, extra: Vec<(String, String)>| {
                for (k, v) in extra {
                    match base.iter_mut().find(|(n, _)| *n == k) {
                        Some(e) => e.1 = v,
                        None => base.push((k, v)),
                    }
                }
                base
            };
            let idx = |ty: &str, cols: &[&str]| IndexReq::Spec(IndexSpec { ty: ty.into(), columns: cols.iter().map(|c| c.to_string()).collect() });
            let (version_fields, mut version_indexes) = if is_root_class {
                (
                    merge(DB_FOR_VERSIONS_TABLE.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect(), fields),
                    INDEXES_FOR_VERSIONS_TABLE.iter().map(|(n, c)| (n.to_string(), idx("index", c))).collect::<Vec<_>>(),
                )
            } else {
                (
                    merge(vec![("RecordID".into(), "Int".into()), ("Version".into(), "Int".into())], fields),
                    vec![
                        ("RecordID_Version".to_string(), idx("unique", &["RecordID", "Version"])),
                        ("RecordID".to_string(), idx("index", &["RecordID"])),
                        ("Version".to_string(), idx("index", &["Version"])),
                    ],
                )
            };
            for (k, v) in non_unique {
                match version_indexes.iter_mut().find(|(n, _)| *n == k) {
                    Some(e) => e.1 = v,
                    None => version_indexes.push((k, v)),
                }
            }
            // Cleanup any orphans
            Self::cleanup_versioned_orphans(ds, sm, &format!("{base_table}_Versions"), &format!("{class_table}_Versions"));
            // Build versions table
            require_table(sm, &format!("{class_table}_Versions"), &version_fields, &version_indexes, true, options);
        } else {
            sm.dont_require_table(&format!("{class_table}_Versions"));
            if self.has_stages() {
                let live_table = self.stage_table_of(&class_table, Stage::Live);
                sm.dont_require_table(&live_table);
            }
        }
    }

    /// cleanupVersionedOrphans()
    fn cleanup_versioned_orphans(
        ds: &DataStore,
        sm: &mut dyn framework::orm::connect::db_schema_manager::DBSchemaManager,
        base_table: &str,
        child_table: &str,
    ) {
        // Skip if tables are the same (ignore case)
        if child_table.eq_ignore_ascii_case(base_table) {
            return;
        }
        // Skip if child table doesn't exist; if it does, ensure query case matches found case
        let tables = sm.table_list();
        let find = |t: &str| tables.iter().find(|(k, _)| *k == t.to_lowercase()).map(|(_, v)| v.clone());
        let Some(child_table) = find(child_table) else { return };
        let mut sql = format!("SELECT \"{child_table}\".\"ID\" FROM \"{child_table}\"");
        if let Some(base_table) = find(base_table) {
            sql = format!(
                "SELECT \"{child_table}\".\"ID\" FROM \"{child_table}\" LEFT JOIN \"{base_table}\" ON \"{child_table}\".\"RecordID\" = \"{base_table}\".\"RecordID\"\n\t\t\t\t\tAND \"{child_table}\".\"Version\" = \"{base_table}\".\"Version\" WHERE (\"{base_table}\".\"ID\" IS NULL)"
            );
        }
        let ids: Vec<i64> = ds
            .query(&sql)
            .map(|(rows, _)| rows.into_iter().filter_map(|r| r.first().and_then(|(_, v)| v.as_int())).collect())
            .unwrap_or_default();
        if !ids.is_empty() {
            framework::orm::db::DB::alteration_message(&format!("Removing {} orphaned versioned records", ids.len()), "deleted");
            let list = ids.iter().map(|i| i.to_string()).collect::<Vec<_>>().join(", ");
            let _ = ds.query(&format!("DELETE FROM \"{child_table}\" WHERE (\"ID\" IN ({list}))"));
        }
    }
}


/// Versioned::augmentSQL() and its helpers for one queried class
struct VersionedQuery<'a> {
    versioned: &'a Versioned,
    class: &'a str,
    stage: Option<&'a str>,
}

impl VersionedQuery<'_> {
    /// baseTable()
    fn base_table(&self) -> String {
        DataObjectSchema::table_name(&DataObjectSchema::base_data_class(self.class))
    }

    /// baseTable($stage)
    fn base_table_in(&self, stage: &str) -> String {
        let t = self.base_table();
        if stage == Stage::Live.name() && self.versioned.has_stages() { format!("{t}_Live") } else { t }
    }

    /// ReadingMode::validateStage()
    fn validated_stage(&self) -> Result<&str, OrmError> {
        match self.stage {
            Some(s) if s == Stage::Draft.name() || s == Stage::Live.name() => Ok(s),
            s => Err(OrmError { class: "InvalidArgumentException", message: format!("Invalid stage name \"{}\"", s.unwrap_or("")), result: None }),
        }
    }

    /// isTableVersioned(): a main table of a class of the same tree
    fn is_table_versioned(&self, table: &str) -> bool {
        let Some(table_class) = DataObjectSchema::table_class(table) else { return false };
        let base_class = DataObjectSchema::base_data_class(self.class);
        if !DataObjectSchema::ancestry(&table_class).iter().any(|c| *c == base_class) {
            return false;
        }
        DataObjectSchema::table_name(&table_class) == table
    }

    /// augmentSQLStage(): every versioned table renamed to the stage's table
    fn augment_sql_stage(&self, query: &mut SQLSelect) -> Result<(), OrmError> {
        if !self.versioned.has_stages() {
            return Ok(());
        }
        let stage = self.validated_stage()?;
        if stage == Stage::Draft.name() {
            return Ok(());
        }
        for table in query.get_from_aliases() {
            if !self.is_table_versioned(&table) {
                continue;
            }
            query.rename_table(&table, &format!("{table}_Live"));
        }
        Ok(())
    }

    /// augmentSQLStageUnique(): the stage, without the IDs of the other stage
    fn augment_sql_stage_unique(&self, query: &mut SQLSelect) -> Result<(), OrmError> {
        if !self.versioned.has_stages() {
            return Ok(());
        }
        self.augment_sql_stage(query)?;
        let stage = self.validated_stage()?;
        let excluding = if stage == Stage::Draft.name() { Stage::Live.name() } else { Stage::Draft.name() };
        // a double rename, so that the stage rename does not touch the subquery
        let temp = format!("ExclusionarySource_{excluding}");
        let excluding_table = self.base_table_in(excluding);
        let base = self.base_table_in(stage);
        query.add_where(&format!("\"{base}\".\"ID\" NOT IN (SELECT \"ID\" FROM \"{temp}\")"), vec![]);
        query.rename_table(&temp, &excluding_table);
        Ok(())
    }

    /// augmentSQLVersioned(): read the `_Versions` tables
    fn augment_sql_versioned(&self, query: &mut SQLSelect, filter_deleted: bool) {
        let base = self.base_table();
        for alias in query.get_from_aliases() {
            if !self.is_table_versioned(&alias) {
                continue;
            }
            if alias != base {
                // the join includes the version
                query.set_join_filter(
                    &alias,
                    &format!(
                        "\"{alias}_Versions\".\"RecordID\" = \"{base}_Versions\".\"RecordID\" AND \"{alias}_Versions\".\"Version\" = \"{base}_Versions\".\"Version\""
                    ),
                );
            }
            query.rename_table(&alias, &format!("{alias}_Versions"));
            // an alias back to the base table, for a later join (`{table}_Draft`)
            query.rename_table(&format!("{alias}_Draft"), &alias);
        }
        for (name, _) in DB_FOR_VERSIONS_TABLE {
            query.select_field(&format!("\"{base}_Versions\".\"{name}\""), Some(name));
        }
        // the record ID is the row's ID
        query.select_field(&format!("\"{base}_Versions\".\"RecordID\""), Some("ID"));
        query.replace_text(&format!("\"{base}_Versions\".\"ID\""), &format!("\"{base}_Versions\".\"RecordID\""));
        query.replace_text(
            &format!("count(DISTINCT \"{base}_Versions\".\"RecordID\")"),
            &format!("count(DISTINCT \"{base}_Versions\".\"ID\")"),
        );
        if filter_deleted {
            query.add_where(&format!("\"{base}_Versions\".\"WasDeleted\" = ?"), vec![PhpValue::Int(0)]);
        }
    }

    /// prepareMaxVersionSubSelect(): MAX(Version) of the `_Versions` table (no condition of the base
    /// query is on `RecordID`, so none is promoted into it)
    fn prepare_max_version_sub_select(&self) -> SQLSelect {
        let base = self.base_table();
        let mut sub = SQLSelect::new(
            vec![(format!("MAX(\"{base}_Versions_Latest\".\"Version\")"), "LatestVersion".into())],
            &format!("{base}_Versions"),
            &format!("{base}_Versions_Latest"),
        );
        sub.rename_table(&base, &format!("{base}_Versions"));
        sub
    }

    /// augmentSQLVersionedLatestInner(): the latest version of each record
    fn augment_sql_versioned_latest_inner(&self, query: &mut SQLSelect, exclude_deleted: bool) -> Result<(), OrmError> {
        self.augment_sql_versioned(query, exclude_deleted);
        let base = self.base_table();
        let mut sub = self.prepare_max_version_sub_select();
        if exclude_deleted {
            sub.add_where(&format!("\"{base}_Versions_Latest\".\"WasDeleted\" = 0"), vec![]);
        }
        // shouldApplySubSelectAsCondition(): `getLimit() === 1` (getLimit() is an array or null, so
        // never) or use_conditions_over_inner_joins (off)
        let should_apply = false;
        if should_apply {
            sub.add_where(&format!("\"{base}_Versions_Latest\".\"RecordID\" = \"{base}_Versions\".\"RecordID\""), vec![]);
            let (sql, params) = sub.sql();
            query.add_where(&format!("\"{base}_Versions\".\"Version\" = ({sql})"), params);
            return Ok(());
        }
        sub.add_select(&format!("\"{base}_Versions_Latest\".\"RecordID\""));
        sub.add_group_by(&format!("\"{base}_Versions_Latest\".\"RecordID\""));
        let (sql, params) = sub.sql();
        query.add_inner_join(
            &format!("({sql})"),
            &format!(
                "\"{base}_Versions_Latest\".\"RecordID\" = \"{base}_Versions\".\"RecordID\"\n            AND \"{base}_Versions_Latest\".\"LatestVersion\" = \"{base}_Versions\".\"Version\""
            ),
            Some(&format!("{base}_Versions_Latest")),
            20,
            params,
        );
        Ok(())
    }

    /// augmentSQLVersionedRemovedFromDraft(): records without a draft row
    fn augment_sql_versioned_removed_from_draft(&self, query: &mut SQLSelect) -> Result<(), OrmError> {
        let base = self.base_table();
        // the temporary alias `{base}_Draft` is renamed back to `{base}` by augmentSQLVersioned()
        query.add_left_join(&format!("{base}_Draft"), &format!("\"{base}\".\"ID\" = \"{base}_Draft\".\"ID\""), None, 20, vec![]);
        query.add_where(&format!("\"{base}_Draft\".\"ID\" IS NULL"), vec![]);
        self.augment_sql_versioned_latest_inner(query, false)
    }

    /// augmentSQLVersionedArchiveOnly(): neither on draft nor live
    fn augment_sql_versioned_archive_only(&self, query: &mut SQLSelect) -> Result<(), OrmError> {
        let base = self.base_table();
        let live = format!("{base}_Live");
        query.add_left_join(&live, &format!("\"{base}\".\"ID\" = \"{live}\".\"ID\""), None, 20, vec![]);
        query.add_where(&format!("\"{live}\".\"ID\" IS NULL"), vec![]);
        self.augment_sql_versioned_removed_from_draft(query)
    }
}
