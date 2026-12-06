//! `SilverStripe\Reports\ExternalLinks\Model` – the broken external links check (its tables; the check
//! itself needs queuedjobs, which is not installed)

pub mod broken_external_link;
pub mod broken_external_page_track;
pub mod broken_external_page_track_status;

/// Register the DataObject classes
pub fn register() {
    use framework::orm::data_object::NoHooks;
    use framework::orm::data_object_schema::register_class;
    static HOOKS: NoHooks = NoHooks;
    register_class(&broken_external_link::SPEC, &HOOKS);
    register_class(&broken_external_page_track::SPEC, &HOOKS);
    register_class(&broken_external_page_track_status::SPEC, &HOOKS);
}
