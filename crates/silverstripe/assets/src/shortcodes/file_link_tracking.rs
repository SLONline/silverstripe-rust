//! `SilverStripe\Assets\Shortcodes\FileLinkTracking` – on write, scan the HTMLText fields of the
//! owner for file links: mark broken links with `ss-broken`, set `HasBrokenFile` and keep the
//! `FileTracking` many_many (FileLink rows) in sync; on delete remove them. PHP applies it to every
//! DataObject; it only acts on classes with HTMLText fields, so the Rust port lists it on those
//! classes (SiteTree).

use framework::orm::data_object::{DataObject, Extension, OrmError};
use framework::orm::data_object_schema::DataObjectSchema;
use framework::orm::field_type::db_field::FieldClass;
use framework::orm::many_many_through_list::ManyManyThroughList;
use framework::orm::{DataStore, Stage};
use framework::php_serialize::PhpValue;
use framework::view::parsers::html_value::HtmlValue;

use super::file_link_tracking_parser::{process, toggle_element_class};

/// The PHP class name of FileLinkTracking.
pub const CLASS: &str = "SilverStripe\\Assets\\Shortcodes\\FileLinkTracking";
const VERSIONED: &str = "SilverStripe\\Versioned\\Versioned";

/// the record key holding the ids of an UnsavedRelationList until the owner has an ID
pub fn unsaved_key(relation: &str) -> String {
    format!("__unsaved_{relation}")
}

/// The FileLinkTracking hooks.
pub struct FileLinkTracking;

/// the HTMLText fields of a class (DataObjectSchema::fieldSpecs + dbObject() instanceof DBHTMLText)
pub fn html_fields(owner: &DataObject) -> Vec<String> {
    DataObjectSchema::field_specs(owner.class())
        .into_iter()
        .filter(|(f, _)| owner.db_object(f).is_some_and(|o| o.class == FieldClass::HTMLText))
        .map(|(f, _)| f)
        .collect()
}

/// `$owner->$relation()->setByIDList($ids)` for a many_many through a polymorphic join class;
/// before the first write the ids wait in an UnsavedRelationList (written by `write_unsaved`)
pub fn set_by_id_list(ds: &DataStore, owner: &mut DataObject, list: ManyManyThroughList, relation: &str, ids: &[i64]) -> Result<(), OrmError> {
    if !owner.is_in_db() {
        let v: Vec<String> = ids.iter().map(|i| i.to_string()).collect();
        owner.set_field(&unsaved_key(relation), PhpValue::Str(v.join(",")));
        return Ok(());
    }
    list.set_by_id_list(ds, ids)
}

/// DataObject::writeRelations(): `addMany()` of the ids an UnsavedRelationList collected
pub fn write_unsaved(ds: &DataStore, owner: &mut DataObject, list: ManyManyThroughList, relation: &str) -> Result<(), OrmError> {
    let key = unsaved_key(relation);
    let ids = owner.get_str(&key);
    if owner.get_field(&key).is_null() {
        return Ok(());
    }
    owner.set_field(&key, PhpValue::Null);
    for id in ids.split(',').filter_map(|s| s.parse::<i64>().ok()) {
        list.add(ds, id)?;
    }
    Ok(())
}

fn file_tracking(owner: &DataObject) -> ManyManyThroughList {
    ManyManyThroughList::for_owner(owner, "SilverStripe\\Assets\\File", super::file_link::CLASS, "Parent", "Linked")
}

/// skip tracking on live for versioned owners
fn skip_live(ds: &DataStore, owner: &DataObject) -> bool {
    ds.get_stage() == Stage::Live && DataObjectSchema::has_extension(owner.class(), VERSIONED)
}

impl FileLinkTracking {
    /// trackLinksInField(): the linked file ids; marks broken links and rewrites the field
    fn track_links_in_field(ds: &DataStore, owner: &mut DataObject, field: &str, any_broken: &mut bool) -> Result<Vec<i64>, OrmError> {
        let mut html = HtmlValue::new(&owner.get_str(field));
        let mut linked: Vec<i64> = vec![];
        for link in process(ds, &html)? {
            if let Some(el) = link.dom_reference {
                toggle_element_class(&mut html, el, "ss-broken", link.broken);
            }
            if link.broken {
                *any_broken = true;
            }
            if link.target != 0 && !linked.contains(&link.target) {
                linked.push(link.target);
            }
        }
        // Update any changed content
        owner.set(ds, field, PhpValue::Str(html.get_content()));
        Ok(linked)
    }

    /// augmentSyncLinkTracking()
    pub fn augment_sync_link_tracking(ds: &DataStore, owner: &mut DataObject) -> Result<(), OrmError> {
        if skip_live(ds, owner) {
            return Ok(());
        }
        let fields = html_fields(owner);
        if fields.is_empty() {
            return Ok(());
        }
        let mut any_broken = false;
        let mut linked: Vec<i64> = vec![];
        for f in fields {
            linked.extend(Self::track_links_in_field(ds, owner, &f, &mut any_broken)?);
        }
        // Soft support for HasBrokenFile db field (e.g. SiteTree)
        if DataObjectSchema::field_spec(owner.class(), "HasBrokenFile").is_some() {
            owner.set(ds, "HasBrokenFile", PhpValue::Bool(any_broken));
        }
        // Update the "FileTracking" many_many.
        let list = file_tracking(owner);
        set_by_id_list(ds, owner, list, "FileTracking", &linked)
    }
}

/// `$owner->syncLinkTracking()`: a class override, else extend('augmentSyncLinkTracking')
pub fn sync_link_tracking(ds: &DataStore, owner: &mut DataObject) -> Result<(), OrmError> {
    match owner.call_method(ds, "syncLinkTracking") {
        Some(r) => r,
        None => owner.extend(ds, "augmentSyncLinkTracking"),
    }
}

impl Extension for FileLinkTracking {
    fn owns(&self) -> &'static [&'static str] {
        &["FileTracking"]
    }

    fn many_many_through(&self, owner: &DataObject, relation: &str) -> Option<ManyManyThroughList> {
        (relation == "FileTracking").then(|| file_tracking(owner))
    }

    fn on_before_write(&self, ds: &DataStore, owner: &mut DataObject) -> Result<(), OrmError> {
        sync_link_tracking(ds, owner)
    }

    fn on_after_write(&self, ds: &DataStore, owner: &mut DataObject) -> Result<(), OrmError> {
        let list = file_tracking(owner);
        write_unsaved(ds, owner, list, "FileTracking")
    }

    fn on_after_delete(&self, ds: &DataStore, owner: &mut DataObject) -> Result<(), OrmError> {
        if skip_live(ds, owner) {
            return Ok(());
        }
        file_tracking(owner).remove_all(ds)
    }

    fn on_hook(&self, ds: &DataStore, owner: &mut DataObject, hook: &str) -> Result<(), OrmError> {
        if hook == "augmentSyncLinkTracking" {
            Self::augment_sync_link_tracking(ds, owner)?;
        }
        Ok(())
    }
}

/// `SilverStripe\ORM\DataObject: extensions: [FileLinkTracking]` (assets/_config/filetracking.yml)
pub fn register() {
    framework::orm::data_object_schema::register_extension(CLASS, &FileLinkTracking);
    framework::forms::default_form_factory::register_update_cms_fields("SilverStripe\\ORM\\DataObject", update_cms_fields);
    framework::orm::data_object_schema::register_class(&super::file_link::SPEC, &super::file_link::HOOKS);
}

/// FileLinkTracking::updateCMSFields(): the FileTracking relation only with `show_file_link_tracking`
pub fn update_cms_fields(obj: &framework::orm::data_object::DataObject, fields: &framework::forms::field_list::FieldList, _ctx: &framework::forms::form_scaffolder::ScaffoldContext) {
    let show = framework::core::config::config::Config::for_class(obj.class()).get_bool("show_file_link_tracking");
    if !show {
        fields.remove_by_name("FileTracking", false);
    }
}
