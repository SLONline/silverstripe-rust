//! `SilverStripe\Versioned\RecursiveStagesService`: compares the draft and live stages of a model and the
//! models it owns (ownership hierarchy walked as a stack, not recursively). Its caches live for the request
//! (`DataStore::cache`) and are flushed after a write or delete (RecursivePublishable::onAfterWrite /
//! onAfterDelete → reset()).

use std::cell::RefCell;
use std::collections::HashMap;

use framework::orm::data_list::DataList;
use framework::orm::data_object::{DataObject, OrmError};
use framework::orm::{DataStore, Stage};

use crate::recursive_publishable::find_owned_with;
use crate::recursive_stages_interface::RecursiveStagesInterface;
use crate::versioned as v;

/// `RecursiveStagesService`.
#[derive(Default)]
pub struct RecursiveStagesService {
    stages_differ_cache: RefCell<HashMap<String, bool>>,
    owned_objects_cache: RefCell<HashMap<String, Vec<DataObject>>>,
}

/// Injector::inst()->get(RecursiveStagesInterface::class): the service of the request
pub fn service(ds: &DataStore) -> std::rc::Rc<RecursiveStagesService> {
    ds.cache::<RecursiveStagesService>()
}

impl RecursiveStagesService {
    /// flushCachedData()
    pub fn flush_cached_data(&self) {
        self.stages_differ_cache.borrow_mut().clear();
        self.owned_objects_cache.borrow_mut().clear();
    }

    /// RecursiveStagesService::reset()
    pub fn reset(ds: &DataStore) {
        service(ds).flush_cached_data();
    }

    /// DataObject::getUniqueKey(): class, ID and the reading mode (Versioned::cacheKeyComponent())
    fn unique_key(ds: &DataStore, object: &DataObject) -> String {
        let mode = match ds.archive_mode() {
            Some(a) => format!("Archive.{}.{}", a.date, a.stage.name()),
            None => format!("Stage.{}", ds.get_stage().name()),
        };
        format!("{}-{}-versionedmode-{mode}", object.class(), object.id())
    }

    /// determineStagesDifferRecursive()
    fn determine_stages_differ_recursive(&self, ds: &DataStore, object: &DataObject) -> Result<bool, OrmError> {
        if !object.exists() {
            // Model hasn't been saved to DB, so there is nothing to inspect
            return Ok(false);
        }
        // Compare existing content (perform full ownership traversal)
        let mut models = std::collections::VecDeque::from([object.clone()]);
        let mut identifiers: Vec<String> = vec![];
        while let Some(model) = models.pop_front() {
            let identifier = Self::object_identifier(&model);
            if identifiers.contains(&identifier) {
                continue;
            }
            identifiers.push(identifier);
            if v::versioned_of(model.class()).is_some() && v::is_modified_on_draft(ds, &model)? {
                // Model is dirty, no need to check the rest of the hierarchy
                return Ok(true);
            }
            models.extend(self.owned_objects(ds, &model)?);
        }
        // Compare deleted content (deleted models are not in the hierarchy any more)
        let draft = self.owned_identifiers(ds, object, Stage::Draft)?;
        let live = self.owned_identifiers(ds, object, Stage::Live)?;
        Ok(draft != live)
    }

    /// getOwnedIdentifiers(): the sorted identifiers of the object and everything it owns in a stage
    fn owned_identifiers(&self, ds: &DataStore, object: &DataObject, stage: Stage) -> Result<Vec<String>, OrmError> {
        let mut identifiers = ds.with_versioned_mode(|| -> Result<Vec<String>, OrmError> {
            ds.set_stage(stage);
            let Some(staged) = DataList::create(object.class()).in_stage(stage).by_id(ds, object.id())? else {
                return Ok(vec![]);
            };
            let mut models = std::collections::VecDeque::from([staged]);
            let mut identifiers: Vec<String> = vec![];
            while let Some(model) = models.pop_front() {
                let identifier = Self::object_identifier(&model);
                if identifiers.contains(&identifier) {
                    continue;
                }
                identifiers.push(identifier);
                models.extend(self.owned_objects(ds, &model)?);
            }
            Ok(identifiers)
        })?;
        // sort($identifiers, SORT_STRING)
        identifiers.sort();
        Ok(identifiers)
    }

    /// getOwnedObjects(): findOwned(false), cached per object and stage
    fn owned_objects(&self, ds: &DataStore, object: &DataObject) -> Result<Vec<DataObject>, OrmError> {
        let stage = ds.get_stage();
        let key = format!("{}-{}", Self::unique_key(ds, object), stage.name());
        if let Some(c) = self.owned_objects_cache.borrow().get(&key) {
            return Ok(c.clone());
        }
        let owned = find_owned_with(ds, object, stage, false)?;
        self.owned_objects_cache.borrow_mut().insert(key, owned.clone());
        Ok(owned)
    }

    /// getObjectIdentifier()
    fn object_identifier(object: &DataObject) -> String {
        format!("{}-{}", object.class(), object.id())
    }
}

impl RecursiveStagesInterface for RecursiveStagesService {
    fn stages_differ_recursive(&self, ds: &DataStore, object: &DataObject) -> Result<bool, OrmError> {
        let key = Self::unique_key(ds, object);
        if let Some(r) = self.stages_differ_cache.borrow().get(&key) {
            return Ok(*r);
        }
        let r = self.determine_stages_differ_recursive(ds, object)?;
        self.stages_differ_cache.borrow_mut().insert(key, r);
        Ok(r)
    }
}
