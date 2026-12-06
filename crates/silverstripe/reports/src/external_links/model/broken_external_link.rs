//! `SilverStripe\Reports\ExternalLinks\Model\BrokenExternalLink` – a broken link found on a page

use framework::control::status_description;
use framework::orm::data_object::{DataObject, OrmError};
use framework::orm::data_object_schema::{ClassSpec, DATA_OBJECT};
use framework::orm::DataStore;
use framework::security::Member;
use framework::view::Engine;

use super::broken_external_page_track::BrokenExternalPageTrack;

/// The PHP class name of BrokenExternalLink.
pub const CLASS: &str = "SilverStripe\\Reports\\ExternalLinks\\Model\\BrokenExternalLink";

/// The DataObject config of the class (the write side).
pub static SPEC: ClassSpec = ClassSpec {
    class: CLASS,
    parent: DATA_OBJECT,
    table_name: Some("BrokenExternalLink"),
    // 2083 is the maximum length of a URL in Internet Explorer.
    db: &[("Link", "Varchar(2083)"), ("HTTPCode", "Int")],
    has_one: &[("Track", super::broken_external_page_track::CLASS), ("Status", super::broken_external_page_track_status::CLASS)],
    has_many: &[],
    defaults: &[],
    extensions: &[],
    cascade_deletes: &[],
    many_many: &[],
    belongs_many_many: &[],
    many_many_through: &[],
};

/// `BrokenExternalLink`: a broken link found on a page.
pub struct BrokenExternalLink;

/// `summary_fields` config
pub const SUMMARY_FIELDS: &[(&str, &str)] =
    &[("Created", "Checked"), ("Link", "External Link"), ("HTTPCodeDescription", "HTTP Error Code"), ("Page.Title", "Page link is on")];

/// `searchable_fields` config
pub const SEARCHABLE_FIELDS: &[(&str, &str)] = &[("HTTPCode", "HTTP Code")];

impl BrokenExternalLink {
    /// Page(): the page of the track
    pub fn page(ds: &DataStore, link: &DataObject) -> Result<Option<DataObject>, OrmError> {
        match link.get_component(ds, "Track")? {
            Some(track) => BrokenExternalPageTrack::page(ds, &track),
            None => Ok(None),
        }
    }

    /// canEdit()
    pub fn can_edit(_member: Option<&Member>) -> bool {
        false
    }

    /// canView(): CMS_ACCESS_CMSMain (the current user by default)
    pub fn can_view(member: Option<&Member>) -> bool {
        member.is_some_and(|m| m.has_permission(&["CMS_ACCESS_CMSMain"]))
    }

    /// getHTTPCodeDescription(): `HTTPResponse::create('', $code)` throws for an unknown code (also 0, so
    /// the "Server Not Available" text is never used)
    pub fn get_http_code_description(link: &DataObject, engine: &Engine) -> String {
        let code = link.get_field("HTTPCode").to_int();
        let description = match status_description(code) {
            Some(d) if code != 0 => d.to_string(),
            Some(_) => engine.translate(&format!("{CLASS}.NOTAVAILABLE"), "Server Not Available"),
            None => engine.translate(&format!("{CLASS}.UNKNOWNRESPONSE"), "Unknown Response Code"),
        };
        format!("{code} ({description})")
    }
}
