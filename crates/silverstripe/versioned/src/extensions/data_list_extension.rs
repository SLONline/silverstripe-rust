//! `SilverStripe\Versioned\Extensions\DataListExtension`: DataList::prepopulateCaches() of a versioned
//! class fills the version number cache of its IDs.

use framework::orm::data_object::OrmError;
use framework::orm::DataStore;

use crate::traits::version_number_cache_trait::VersionNumberCache;

/// `DataListExtension` (Extension of DataList).
pub struct DataListExtension;

impl DataListExtension {
    /// onPrepopulateCaches($ids)
    pub fn on_prepopulate_caches(ds: &DataStore, data_class: &str, ids: &[i64]) -> Result<(), OrmError> {
        if crate::versioned::versioned_of(data_class).is_none() {
            return Ok(());
        }
        // Version number cache
        VersionNumberCache::prepopulate_version_number_cache(ds, data_class, Some(ids))
    }
}
