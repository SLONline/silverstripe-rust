//! SilverStripe\ORM\Relation: a list of related records that can be replaced by an ID list

use crate::orm::data_object::OrmError;
use crate::orm::DataStore;

pub trait Relation {
    /// setByIDList($idList)
    fn set_by_id_list(&mut self, ds: &DataStore, ids: &[i64]) -> Result<(), OrmError>;
    /// getIDList(): the IDs of the related records (unsorted)
    fn get_id_list(&self, ds: &DataStore) -> Result<Vec<i64>, OrmError>;
}
