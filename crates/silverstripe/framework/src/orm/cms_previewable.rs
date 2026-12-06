//! `SilverStripe\ORM\CMSPreviewable` – a record the CMS can show in its preview panel.
//!
//! The CMS reads it through `NavigatorRecord` (admin) and `ChangeSetItemObject::preview()` (versioned); a
//! model of another module implements this trait for the record type it wraps.

/// A record with a CMS preview link, MIME type and edit link.
pub trait CMSPreviewable {
    /// PreviewLink($action = null): the URL the preview panel shows; None (or empty) disables the preview
    fn preview_link(&self, action: Option<&str>) -> Option<String>;
    /// getMimeType(): the MIME type of the preview (`text/html` for pages)
    fn get_mime_type(&self) -> String;
    /// getCMSEditLink(): the link to the record's edit form in the CMS
    fn get_cms_edit_link(&self) -> Option<String>;
}
