//! `SilverStripe\Assets\AssetControlExtension` – keeps the files of a record in the right store: on
//! write the files of the prior record are deleted unless another stage still uses them, files of a
//! draft record are protected, files of a live record anyone can view are public. On delete the
//! files no stage uses any more are deleted. PHP applies it to every DataObject and acts on classes
//! with a DBFile field; the Rust port lists it on File (the only such class).
//! keep_archived_assets (default false: archived files are deleted) is the config of the owner class
//! (`File.keep_archived_assets`, merged with `AssetControlExtension.keep_archived_assets`); the Rust port has no YAML
//! config, so `keep_archived_assets()` reads it from the environment (SS_KEEP_ARCHIVED_ASSETS=1).

use framework::orm::data_list::DataList;
use framework::orm::data_object::{DataObject, Extension, OrmError};
use framework::orm::data_object_schema::DataObjectSchema;
use framework::orm::{DataStore, Stage};

use crate::asset_manipulation_list::{Asset, AssetManipulationList, State};
use crate::store::AssetStore;

/// The PHP class name of AssetControlExtension.
pub const CLASS: &str = "SilverStripe\\Assets\\AssetControlExtension";

/// The AssetControlExtension hooks.
pub struct AssetControlExtension;

/// isVersioned(): Versioned with stages
fn is_versioned(record: &DataObject) -> bool {
    versioned::versioned::versioned_of(record.class()).is_some_and(|v| v.has_stages())
}

/// findAssets(): the DBFile value (without variant) when the file exists in the store
fn find_assets(ds: &DataStore, record: &DataObject) -> Vec<Asset> {
    let filename = record.get_str("FileFilename");
    let hash = record.get_str("FileHash");
    let variant = record.get_str("FileVariant");
    if filename.is_empty() || !AssetStore::new(&ds.base_path).exists(&filename, &hash, &variant) {
        return vec![];
    }
    vec![(filename, hash)]
}

/// getRecordState(): non-live versions are protected, otherwise public when anonymous visitors can view it
fn record_state(ds: &DataStore, record: &DataObject, stage: Stage) -> State {
    if is_versioned(record) && stage != Stage::Live {
        return State::Protected;
    }
    let file = crate::File {
        id: record.id(),
        class_name: record.class().to_string(),
        name: None,
        title: None,
        filename: None,
        hash: None,
        parent_id: record.get_field("ParentID").to_int(),
        can_view_type: Some(record.get_str("CanViewType")),
        version: record.get_field("Version").to_int(),
        ..Default::default()
    };
    if file.anonymous_can_view(ds, stage) {
        State::Public
    } else {
        State::Protected
    }
}

fn add_assets_from_record(ds: &DataStore, m: &mut AssetManipulationList, record: &DataObject, state: State) {
    for a in find_assets(ds, record) {
        m.add_asset(a, state);
    }
}

/// addAssetsFromOtherStages(): whitelist the files the record uses in the other stages
fn add_assets_from_other_stages(ds: &DataStore, m: &mut AssetManipulationList, owner: &DataObject) -> Result<(), OrmError> {
    if !is_versioned(owner) || !owner.is_in_db() {
        return Ok(());
    }
    for stage in [Stage::Draft, Stage::Live] {
        if stage == ds.get_stage() {
            continue;
        }
        let Some(record) = versioned::versioned::get_by_stage(&owner.base_class(), stage).by_id(ds, owner.id())? else { continue };
        let state = record_state(ds, &record, stage);
        add_assets_from_record(ds, m, &record, state);
    }
    Ok(())
}

/// `keep_archived_assets` config of File / AssetControlExtension (environment SS_KEEP_ARCHIVED_ASSETS)
pub fn keep_archived_assets() -> bool {
    std::env::var("SS_KEEP_ARCHIVED_ASSETS").is_ok_and(|v| !v.is_empty() && v != "0" && !v.eq_ignore_ascii_case("false"))
}

/// processManipulation(): delete (or with keep_archived_assets on a versioned record: protect) the deleted assets,
/// publish, then protect
fn process_manipulation(ds: &DataStore, owner: &DataObject, m: &AssetManipulationList) {
    let store = AssetStore::new(&ds.base_path);
    if keep_archived_assets() && is_versioned(owner) {
        for (f, h) in m.public_assets() {
            store.swap_publish(f, h);
        }
        // Archived assets are kept protected
        for (f, h) in m.deleted_assets() {
            store.protect(f, h);
        }
    } else {
        for (f, h) in m.deleted_assets() {
            store.delete(f, h);
        }
        for (f, h) in m.public_assets() {
            store.publish(f, h);
        }
    }
    for (f, h) in m.protected_assets() {
        store.protect(f, h);
    }
}

fn has_assets(owner: &DataObject) -> bool {
    DataObjectSchema::field_specs(owner.class()).iter().any(|(f, _)| f == "FileFilename")
}

impl Extension for AssetControlExtension {
    fn on_before_write(&self, ds: &DataStore, owner: &mut DataObject) -> Result<(), OrmError> {
        if !has_assets(owner) {
            return Ok(());
        }
        let mut m = AssetManipulationList::default();
        // Mark overwritten object as deleted
        if owner.is_in_db() {
            if let Some(prior) = DataList::create(owner.class()).by_id(ds, owner.id())? {
                add_assets_from_record(ds, &mut m, &prior, State::Deleted);
            }
        }
        // Add assets from new record with the correct visibility rules
        let state = record_state(ds, owner, ds.get_stage());
        add_assets_from_record(ds, &mut m, owner, state);
        add_assets_from_other_stages(ds, &mut m, owner)?;
        process_manipulation(ds, owner, &m);
        Ok(())
    }

    fn on_after_delete(&self, ds: &DataStore, owner: &mut DataObject) -> Result<(), OrmError> {
        if !has_assets(owner) {
            return Ok(());
        }
        let mut m = AssetManipulationList::default();
        add_assets_from_record(ds, &mut m, owner, State::Deleted);
        add_assets_from_other_stages(ds, &mut m, owner)?;
        process_manipulation(ds, owner, &m);
        Ok(())
    }
}
