//! `SilverStripe\CMS\Model\SiteTreeLinkTracking` – on write, scan the HTMLText fields for links
//! (SiteTreeLinkTracking_Parser): mark broken ones with `ss-broken`, set `HasBrokenLink` and keep
//! the `LinkTracking` many_many (SiteTreeLink rows) in sync; on delete remove them. PHP applies it
//! to every DataObject; it only acts on classes with HTMLText fields, so the Rust port lists it on
//! SiteTree.

use assets::shortcodes::file_link_tracking::{html_fields, set_by_id_list, sync_link_tracking, write_unsaved, CLASS as FILE_LINK_TRACKING};
use assets::shortcodes::file_link_tracking_parser::toggle_element_class;
use framework::orm::data_object::{DataObject, Extension, OrmError};
use framework::orm::data_object_schema::DataObjectSchema;
use framework::orm::many_many_through_list::ManyManyThroughList;
use framework::orm::{DataStore, Stage};
use framework::php_serialize::PhpValue;
use framework::view::parsers::html_value::HtmlValue;

use super::site_tree_link_tracking_parser::process;

/// The PHP class name of SiteTreeLinkTracking.
pub const CLASS: &str = "SilverStripe\\CMS\\Model\\SiteTreeLinkTracking";

/// The SiteTreeLinkTracking hooks.
pub struct SiteTreeLinkTracking;

/// `$owner->LinkTracking()`
pub fn link_tracking(owner: &DataObject) -> ManyManyThroughList {
    ManyManyThroughList::for_owner(owner, super::site_tree::CLASS, super::site_tree_link::CLASS, "Parent", "Linked")
}

/// skip tracking on live for versioned owners
fn skip_live(ds: &DataStore, owner: &DataObject) -> bool {
    ds.get_stage() == Stage::Live && DataObjectSchema::has_extension(owner.class(), versioned::versioned::CLASS)
}

impl SiteTreeLinkTracking {
    /// trackLinksInField(): the linked page ids; marks broken links and rewrites the field
    fn track_links_in_field(ds: &DataStore, owner: &mut DataObject, field: &str, any_broken: &mut bool) -> Result<Vec<i64>, OrmError> {
        let mut html = HtmlValue::new(&owner.get_str(field));
        let mut linked: Vec<i64> = vec![];
        for link in process(ds, &html)? {
            // Toggle highlight class to element
            toggle_element_class(&mut html, link.dom_reference, "ss-broken", link.broken);
            if link.broken {
                *any_broken = true;
            }
            if let Some(id) = link.target.filter(|_| link.ty == "sitetree").filter(|t| *t != 0) {
                if !linked.contains(&id) {
                    linked.push(id);
                }
            }
        }
        // Update any changed content
        owner.set(ds, field, PhpValue::Str(html.get_content()));
        Ok(linked)
    }

    /// augmentSyncLinkTracking()
    fn augment_sync_link_tracking(ds: &DataStore, owner: &mut DataObject) -> Result<(), OrmError> {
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
        // Soft support for HasBrokenLink db field (e.g. SiteTree)
        if DataObjectSchema::field_spec(owner.class(), "HasBrokenLink").is_some() {
            owner.set(ds, "HasBrokenLink", PhpValue::Bool(any_broken));
        }
        // Update the "LinkTracking" many_many.
        let list = link_tracking(owner);
        set_by_id_list(ds, owner, list, "LinkTracking", &linked)
    }
}

impl Extension for SiteTreeLinkTracking {
    fn on_before_write(&self, ds: &DataStore, owner: &mut DataObject) -> Result<(), OrmError> {
        // Trigger link tracking (unless this would also be triggered by FileLinkTracking)
        if !DataObjectSchema::has_extension(owner.class(), FILE_LINK_TRACKING) {
            sync_link_tracking(ds, owner)?;
        }
        Ok(())
    }

    fn on_after_write(&self, ds: &DataStore, owner: &mut DataObject) -> Result<(), OrmError> {
        let list = link_tracking(owner);
        write_unsaved(ds, owner, list, "LinkTracking")
    }

    fn on_after_delete(&self, ds: &DataStore, owner: &mut DataObject) -> Result<(), OrmError> {
        if skip_live(ds, owner) {
            return Ok(());
        }
        link_tracking(owner).remove_all(ds)
    }

    fn on_hook(&self, ds: &DataStore, owner: &mut DataObject, hook: &str) -> Result<(), OrmError> {
        if hook == "augmentSyncLinkTracking" {
            Self::augment_sync_link_tracking(ds, owner)?;
        }
        Ok(())
    }
}

/// SiteTreeLinkTracking::updateCMSFields(): the LinkTracking relation only with `show_sitetree_link_tracking`
pub fn update_cms_fields(obj: &framework::orm::data_object::DataObject, fields: &framework::forms::field_list::FieldList, _ctx: &framework::forms::form_scaffolder::ScaffoldContext) {
    let show = framework::core::config::config::Config::for_class(obj.class()).get_bool("show_sitetree_link_tracking");
    if !show {
        fields.remove_by_name("LinkTracking", false);
    }
}
