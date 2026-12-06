//! `SilverStripe\Versioned\Traits\VersionNumberCacheTrait`: the cache of Versioned::get_versionnumber_by_stage()
//! (`Versioned::$cache_versionnumber`), per base class and stage, and its prepopulation for a list of IDs.
//! It lives for the request (`DataStore::cache`) and is flushed by a write or delete of a versioned record
//! (Versioned::onFlushCache()).

use std::cell::RefCell;
use std::collections::HashMap;

use framework::orm::data_object::OrmError;
use framework::orm::data_object_schema::DataObjectSchema;
use framework::orm::{DataStore, Stage};
use framework::php_serialize::PhpValue;

/// Versioned.prepopulate_versionnumber_cache
pub fn prepopulate_versionnumber_cache() -> bool {
    framework::core::config::config::Config::for_class("SilverStripe\\Versioned\\Versioned").get_bool("prepopulate_versionnumber_cache")
}

/// the cached version numbers of one base class and stage (0: not on the stage)
#[derive(Default, Clone, Debug)]
pub struct StageCache {
    /// `'_complete' => true`: every record of the stage is cached, a missing ID is not on the stage
    pub complete: bool,
    /// The version number by record ID (0: not on the stage).
    pub ids: HashMap<i64, i64>,
}

/// `Versioned::$cache_versionnumber`
#[derive(Default)]
pub struct VersionNumberCache {
    map: RefCell<HashMap<(String, &'static str), StageCache>>,
}

fn cache(ds: &DataStore) -> std::rc::Rc<VersionNumberCache> {
    ds.cache::<VersionNumberCache>()
}

impl VersionNumberCache {
    /// a cached version: Some(Some(v)) / Some(None) (cached, not on the stage), None (not cached)
    pub fn lookup(ds: &DataStore, base_class: &str, stage: Stage, id: i64) -> Option<Option<i64>> {
        let c = cache(ds);
        let map = c.map.borrow();
        let s = map.get(&(base_class.to_string(), stage.name()))?;
        match s.ids.get(&id) {
            // `?: null`
            Some(v) => Some((*v != 0).then_some(*v)),
            None if s.complete => Some(None),
            None => None,
        }
    }

    /// store a version (`$version ?: 0`)
    pub fn store(ds: &DataStore, base_class: &str, stage: Stage, id: i64, version: Option<i64>) {
        cache(ds).map.borrow_mut().entry((base_class.to_string(), stage.name())).or_default().ids.insert(id, version.unwrap_or(0));
    }

    /// `$cache_versionnumber[$baseClass][$stage][$id] = null` (deleteFromStage())
    pub fn forget(ds: &DataStore, base_class: &str, stage: Stage, id: i64) {
        if let Some(s) = cache(ds).map.borrow_mut().get_mut(&(base_class.to_string(), stage.name())) {
            s.ids.remove(&id);
        }
    }

    /// Versioned::onFlushCache(): `Versioned::$cache_versionnumber = []`
    pub fn reset(ds: &DataStore) {
        cache(ds).map.borrow_mut().clear();
    }

    /// the cache of a base class and stage (for inspection)
    pub fn stage_cache(ds: &DataStore, base_class: &str, stage: Stage) -> Option<StageCache> {
        cache(ds).map.borrow().get(&(base_class.to_string(), stage.name())).cloned()
    }

    /// prepopulateVersionNumberCache($dataClass, $ids): the draft stage, and the live one of a versioned class
    pub fn prepopulate_version_number_cache(ds: &DataStore, data_class: &str, ids: Option<&[i64]>) -> Result<(), OrmError> {
        let mut stages = vec![Stage::Draft];
        if crate::versioned::versioned_of(data_class).is_some() {
            stages.push(Stage::Live);
        }
        for stage in stages {
            Self::prepopulate_version_number_cache_for_stage(ds, data_class, stage, ids)?;
        }
        Ok(())
    }

    /// prepopulateVersionNumberCacheForStage(): the versions of the IDs (of every record without IDs, which
    /// marks the cache complete) in one query
    pub fn prepopulate_version_number_cache_for_stage(ds: &DataStore, data_class: &str, stage: Stage, ids: Option<&[i64]>) -> Result<(), OrmError> {
        let ids = ids.unwrap_or(&[]);
        if !prepopulate_versionnumber_cache() {
            return Ok(());
        }
        let base_class = DataObjectSchema::base_data_class(data_class);
        let stage_table = DataObjectSchema::stage_table(&base_class, stage);
        // DataList.use_placeholders_for_integer_ids is off: the IDs are ints, inlined
        let filter = if ids.is_empty() {
            // If we are caching IDs for _all_ records then we can mark this cache as "complete"
            cache(ds).map.borrow_mut().insert((base_class.clone(), stage.name()), StageCache { complete: true, ids: HashMap::new() });
            String::new()
        } else {
            format!("WHERE \"ID\" IN ({})", ids.iter().map(|i| i.to_string()).collect::<Vec<_>>().join(", "))
        };
        let (rows, _) = ds.query(&format!("SELECT \"ID\", \"Version\" FROM \"{stage_table}\" {filter}")).map_err(OrmError::db)?;
        let versions: Vec<(i64, i64)> = rows
            .iter()
            .map(|r| {
                let get = |k: &str| r.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone()).unwrap_or(PhpValue::Null);
                (get("ID").to_int(), get("Version").to_int())
            })
            .collect();
        let c = cache(ds);
        let mut map = c.map.borrow_mut();
        let entry = map.entry((base_class, stage.name())).or_default();
        if !ids.is_empty() {
            for id in ids {
                let version = versions.iter().find(|(vid, _)| vid == id).map(|(_, v)| *v).unwrap_or(0);
                entry.ids.insert(*id, version);
            }
        } else {
            for (id, version) in versions {
                entry.ids.insert(id, version);
            }
        }
        Ok(())
    }
}
