//! `SilverStripe\Reports\ExternalLinks\Model\BrokenExternalPageTrackStatus` – one run of the check

use framework::orm::data_object_schema::{ClassSpec, DATA_OBJECT};

/// The PHP class name of BrokenExternalPageTrackStatus.
pub const CLASS: &str = "SilverStripe\\Reports\\ExternalLinks\\Model\\BrokenExternalPageTrackStatus";

/// The DataObject config of the class (the write side).
pub static SPEC: ClassSpec = ClassSpec {
    class: CLASS,
    parent: DATA_OBJECT,
    table_name: Some("BrokenExternalPageTrackStatus"),
    db: &[("Status", "Enum(\"Completed, Running\", \"Running\")"), ("JobInfo", "Varchar(255)")],
    has_one: &[],
    has_many: &[
        ("TrackedPages", super::broken_external_page_track::CLASS),
        ("BrokenLinks", super::broken_external_link::CLASS),
    ],
    defaults: &[],
    extensions: &[],
    cascade_deletes: &[],
    many_many: &[],
    belongs_many_many: &[],
    many_many_through: &[],
};

/// `BrokenExternalPageTrackStatus`: one run of the check.
pub struct BrokenExternalPageTrackStatus;

use framework::orm::data_list::DataList;
use framework::orm::data_object::{DataObject, OrmError};
use framework::orm::DataStore;
use framework::php_serialize::PhpValue;

impl BrokenExternalPageTrackStatus {
    /// get_latest(): the newest status
    pub fn get_latest(ds: &DataStore) -> Result<Option<DataObject>, OrmError> {
        DataList::create(CLASS).sort("ID", "DESC").first(ds)
    }

    /// TrackedPages()
    pub fn tracked_pages(status: &DataObject) -> DataList {
        DataList::create(super::broken_external_page_track::CLASS).filter("StatusID", PhpValue::Int(status.id()))
    }

    /// getIncompleteTracks()
    pub fn get_incomplete_tracks(status: &DataObject) -> DataList {
        Self::tracked_pages(status).filter("Processed", PhpValue::Int(0))
    }

    /// getTotalPages()
    pub fn get_total_pages(ds: &DataStore, status: &DataObject) -> Result<i64, OrmError> {
        Self::tracked_pages(status).count(ds)
    }

    /// getCompletedPages()
    pub fn get_completed_pages(ds: &DataStore, status: &DataObject) -> Result<i64, OrmError> {
        Self::tracked_pages(status).filter("Processed", PhpValue::Int(1)).count(ds)
    }

    /// get_or_create(): the running status, else a new one
    pub fn get_or_create(ds: &DataStore) -> Result<DataObject, OrmError> {
        if let Some(mut status) = Self::get_latest(ds)? {
            if status.get_str("Status") == "Running" {
                Self::update_status(ds, &mut status)?;
                return Ok(status);
            }
        }
        Self::create_status(ds)
    }

    /// create_status(): a new status with a track for every page of the draft stage
    pub fn create_status(ds: &DataStore) -> Result<DataObject, OrmError> {
        let mut status = DataObject::create(ds, CLASS);
        Self::update_job_info(ds, &mut status, "Creating new tracking object")?;
        // Versioned::get_by_stage(SiteTree::class, 'Stage')->sort(null)->column('ID'): no ORDER BY, so the
        // rows come in the order MySQL reads them (a covering index)
        let (rows, _) = ds.query("SELECT DISTINCT \"SiteTree\".\"ID\" FROM \"SiteTree\"").map_err(OrmError::db)?;
        let page_ids: Vec<i64> = rows.iter().filter_map(|r| r.first().map(|(_, v)| v.to_int())).collect();
        for page_id in page_ids {
            let mut track_page = DataObject::create(ds, super::broken_external_page_track::CLASS);
            track_page.set_field("PageID", PhpValue::Int(page_id));
            track_page.set_field("StatusID", PhpValue::Int(status.id()));
            track_page.write(ds)?;
        }
        Ok(status)
    }

    /// updateJobInfo()
    pub fn update_job_info(ds: &DataStore, status: &mut DataObject, message: &str) -> Result<(), OrmError> {
        status.set_field("JobInfo", PhpValue::str(message));
        status.write(ds)?;
        Ok(())
    }

    /// updateStatus(): Completed once every tracked page is processed
    pub fn update_status(ds: &DataStore, status: &mut DataObject) -> Result<(), OrmError> {
        if Self::get_completed_pages(ds, status)? == Self::get_total_pages(ds, status)? {
            status.set_field("Status", PhpValue::str("Completed"));
            Self::update_job_info(ds, status, "Setting to completed")?;
        }
        Ok(())
    }
}
