//! `SilverStripe\Reports\ExternalLinks\Model\BrokenExternalPageTrack` – a page checked for broken links

use framework::orm::data_object_schema::{ClassSpec, DATA_OBJECT};

/// The PHP class name of BrokenExternalPageTrack.
pub const CLASS: &str = "SilverStripe\\Reports\\ExternalLinks\\Model\\BrokenExternalPageTrack";

/// The DataObject config of the class (the write side).
pub static SPEC: ClassSpec = ClassSpec {
    class: CLASS,
    parent: DATA_OBJECT,
    table_name: Some("BrokenExternalPageTrack"),
    db: &[("Processed", "Boolean")],
    has_one: &[("Page", "SilverStripe\\CMS\\Model\\SiteTree"), ("Status", super::broken_external_page_track_status::CLASS)],
    has_many: &[("BrokenLinks", super::broken_external_link::CLASS)],
    defaults: &[],
    extensions: &[],
    cascade_deletes: &[],
    many_many: &[],
    belongs_many_many: &[],
    many_many_through: &[],
};

/// `BrokenExternalPageTrack`: a page checked in a run of the check.
pub struct BrokenExternalPageTrack;

use framework::orm::data_list::DataList;
use framework::orm::data_object::{DataObject, OrmError};
use framework::orm::{DataStore, Stage};
use framework::php_serialize::PhpValue;

impl BrokenExternalPageTrack {
    /// Page(): the page of the draft stage
    pub fn page(ds: &DataStore, track: &DataObject) -> Result<Option<DataObject>, OrmError> {
        DataList::create("SilverStripe\\CMS\\Model\\SiteTree").in_stage(Stage::Draft).by_id(ds, track.get_field("PageID").to_int())
    }

    /// BrokenLinks()
    pub fn broken_links(track: &DataObject) -> DataList {
        DataList::create(super::broken_external_link::CLASS).filter("TrackID", PhpValue::Int(track.id()))
    }
}
