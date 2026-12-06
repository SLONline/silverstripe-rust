//! `SilverStripe\CMS\Model\VirtualPage` – the write side: its DataObject config, the
//! CopyContentFromID setter, onBeforeWrite() (refreshFromCopied) and the syncLinkTracking() override.
//! validate() ("can be root") is not ported: no page class sets `can_be_root: false`.

use framework::orm::data_list::DataList;
use framework::orm::data_object::{DataObject, DataObjectHooks, OrmError};
use framework::orm::data_object_schema::{ClassSpec, DataObjectSchema};
use framework::orm::{DataStore, Stage};
use framework::php_serialize::PhpValue;

/// The PHP class name of VirtualPage.
pub const CLASS: &str = "SilverStripe\\CMS\\Model\\VirtualPage";

/// The DataObject config of the class (the write side).
pub static SPEC: ClassSpec = ClassSpec {
    class: CLASS,
    parent: "Page",
    table_name: Some("VirtualPage"),
    db: &[("VersionID", "Int"), ("CustomMetaDescription", "Text"), ("CustomExtraMeta", "HTMLText")],
    has_one: &[("CopyContentFrom", super::site_tree::CLASS)],
    has_many: &[],
    defaults: &[],
    extensions: &[],
    cascade_deletes: &[],
    many_many: &[],
    belongs_many_many: &[],
    many_many_through: &[],
};

/// fields that are not copied from the source page
const NON_VIRTUAL_FIELDS: &[&str] = &[
    "ID", "ClassName", "ObsoleteClassName", "SecurityTypeID", "OwnerID", "ParentID", "URLSegment", "Sort", "Status",
    "ShowInMenus", "ShowInSearch", "Version", "Embargo", "Expiry", "CanViewType", "CanEditType", "CopyContentFromID",
    "HasBrokenLink",
];

/// fields initially copied to virtual pages but left modifiable after that
const INITIALLY_COPIED_FIELDS: &[&str] = &["ShowInMenus", "ShowInSearch", "URLSegment"];

/// The VirtualPage ORM hooks.
pub struct VirtualPage;

/// The ORM hooks (`DataObjectHooks`) of the class.
pub static HOOKS: VirtualPage = VirtualPage;

impl VirtualPage {
    /// VirtualPage::getField(): every field of the copied record except the non-virtual ones
    /// (ID, ClassName, ParentID, URLSegment, Sort, ShowInMenus, ShowInSearch, Version, CanViewType, ...)
    pub fn virtualise(rec: &mut super::SiteTree, src: &std::rc::Rc<super::SiteTree>) {
        rec.title = src.title.clone();
        rec.menu_title = src.menu_title.clone();
        rec.content = src.content.clone();
        rec.meta_description = src.meta_description.clone();
        rec.extra_meta = src.extra_meta.clone();
        rec.last_edited = src.last_edited.clone();
        rec.created = src.created.clone();
        rec.error_code = src.error_code;
        rec.redirection_type = src.redirection_type.clone();
        rec.external_url = src.external_url.clone();
        rec.link_to_id = src.link_to_id;
        rec.copy_source = Some(std::sync::Arc::new((**src).clone()));
    }

    /// CopyContentFrom()
    pub(crate) fn copy_content_from(ds: &DataStore, obj: &DataObject) -> Result<Option<DataObject>, OrmError> {
        // the has_one getter keeps the Versioned mode of the record (latest_versions: archived pages too;
        // a record read at a version reads the source at the date of that version). PHP caches the
        // component when forceChange() in writeToStage reads the virtual fields, before the mode becomes
        // stage, so a rolled back virtual page copies the source as it was then.
        if let Some(mode) = versioned::versioned::inherited_mode(ds, obj)? {
            let id = obj.get_field("CopyContentFromID").to_int();
            if id == 0 {
                return Ok(None);
            }
            let base = format!("{}_Versions", DataObjectSchema::base_data_table(super::site_tree::CLASS));
            let found = versioned::versioned::select_versions(
                ds,
                super::site_tree::CLASS,
                &mode,
                &format!("\"{base}\".\"RecordID\" = ?"),
                vec![PhpValue::Int(id)],
                None,
            )?;
            return Ok(found.into_iter().next());
        }
        obj.get_component(ds, "CopyContentFrom")
    }

    /// getVirtualFields(): the db fields of the source that are not in getNonVirtualisedFields()
    pub(crate) fn virtual_fields(source: &DataObject) -> Vec<String> {
        DataObjectSchema::field_specs(source.class())
            .into_iter()
            .map(|(n, _)| n)
            .filter(|n| !NON_VIRTUAL_FIELDS.contains(&n.as_str()) && !INITIALLY_COPIED_FIELDS.contains(&n.as_str()))
            .collect()
    }

    /// refreshFromCopied(): copy the fields of the source page
    fn refresh_from_copied(ds: &DataStore, obj: &mut DataObject) -> Result<(), OrmError> {
        // Skip if copied record isn't available
        let Some(source) = Self::copy_content_from(ds, obj)? else { return Ok(()) };
        // copy certain fields only when copying the source page for the first time
        if obj.is_changed(Some("CopyContentFromID"), 2) && obj.get_field("CopyContentFromID").truthy() {
            for f in INITIALLY_COPIED_FIELDS {
                obj.set(ds, f, source.get_field(f));
            }
        }
        // Copy fields to the original record in case the class type changes
        for f in Self::virtual_fields(&source) {
            obj.set(ds, &f, source.get_field(&f));
        }
        Ok(())
    }

    /// syncLinkTracking(): broken when the source page does not exist in draft
    fn sync_link_tracking(ds: &DataStore, obj: &mut DataObject) -> Result<(), OrmError> {
        let id = obj.get_field("CopyContentFromID");
        let broken = if id.truthy() {
            DataList::create(super::site_tree::CLASS).in_stage(Stage::Draft).filter("ID", id).count(ds)? == 0
        } else {
            true
        };
        obj.set(ds, "HasBrokenLink", PhpValue::Bool(broken));
        Ok(())
    }
}

impl DataObjectHooks for VirtualPage {
    /// setCopyContentFromID(): pages cannot virtualise other virtual pages
    fn set_property(&self, ds: &DataStore, obj: &mut DataObject, name: &str, value: &PhpValue) -> bool {
        if name != "CopyContentFromID" {
            return false;
        }
        let mut val = value.clone();
        if val.truthy() {
            let id = val.to_int();
            if let Ok(Some(o)) = DataObject::get_by_id(ds, super::site_tree::CLASS, id) {
                if DataObjectSchema::ancestry(o.class()).iter().any(|c| c == CLASS) {
                    val = PhpValue::Int(0);
                }
            }
        }
        obj.set_field("CopyContentFromID", val);
        true
    }

    /// onBeforeWrite(): refreshFromCopied() before parent::onBeforeWrite()
    fn on_before_write(&self, ds: &DataStore, obj: &mut DataObject) -> Result<(), OrmError> {
        Self::refresh_from_copied(ds, obj)
    }

    fn extensions_after(&self, hook: &str) -> bool {
        hook == "onBeforeWrite"
    }

    /// getField(): a virtualised field (isFieldVirtualised()) comes from CopyContentFrom()
    fn get_field(&self, ds: &DataStore, obj: &DataObject, field: &str) -> Option<Result<PhpValue, OrmError>> {
        // Don't defer if field is non-virtualised
        if NON_VIRTUAL_FIELDS.contains(&field) || INITIALLY_COPIED_FIELDS.contains(&field) {
            return None;
        }
        // Don't defer if no virtual page
        let source = match Self::copy_content_from(ds, obj) {
            Ok(Some(s)) if s.is_in_db() => s,
            Ok(_) => return None,
            Err(e) => return Some(Err(e)),
        };
        // Check if copied object has this field
        DataObjectSchema::field_specs(source.class()).iter().any(|(n, _)| n == field).then(|| Ok(source.get_field(field)))
    }

    fn method(&self, ds: &DataStore, obj: &mut DataObject, name: &str) -> Option<Result<(), OrmError>> {
        (name == "syncLinkTracking").then(|| Self::sync_link_tracking(ds, obj))
    }

    fn owns(&self) -> &'static [&'static str] {
        &["CopyContentFrom"]
    }
}

/// VirtualPage::getCMSFields(): the source page field, the virtual fields read-only, the message about the source
/// and the meta overrides
pub fn get_cms_fields(record: &super::site_tree_cms_fields::SiteTreeRecord, fields: &framework::forms::field_list::FieldList, e: &framework::view::Engine) {
    use super::SiteTreeStore;
    use framework::forms::form_field::{rc, FormFieldTrait};
    use framework::forms::literal_field::LiteralField;
    use framework::forms::text_field::TextField;
    use framework::forms::textarea_field::TextareaField;
    use framework::forms::tree_dropdown_field::{TreeDropdownField, TreeDropdownSource};
    use framework::view::dbfield::raw2xml;
    use std::rc::Rc;

    let store = &record.st.store;
    // the scaffolded has_one field (SiteTree::scaffoldFormFieldForHasOne()), moved before the Title
    let singular = crate::controllers::cms_main::i18n_singular_name(e, super::site_tree::CLASS);
    let source: Rc<dyn TreeDropdownSource> = Rc::new(crate::forms::cms_main_add_form::SiteTreeSource {
        env: Rc::new(crate::model::site_tree_cms_fields::AdminStore(record.st.clone())),
        search_or_choose: e.t("SilverStripe\\Forms\\DropdownField.SEARCH_OR_CHOOSE_MODEL", "(Search or choose {name})", &[("name", singular)]),
    });
    let title = e.translate(&format!("{CLASS}.has_one_CopyContentFrom"), "Copy content from");
    let mut copy_content_from_field = TreeDropdownField::new("CopyContentFromID", Some(PhpValue::Str(title)), super::site_tree::CLASS, source);
    copy_content_from_field.form_field.value = PhpValue::Null;
    let _ = fields.add_field_to_tab("Root.Main", rc(copy_content_from_field), Some("Title"));

    let copied = VirtualPage::copy_content_from(store, &record.obj).ok().flatten();
    // Setup virtual fields
    if let Some(copied) = &copied {
        for name in VirtualPage::virtual_fields(copied) {
            if let Some(field) = fields.data_field_by_name(&name) {
                let readonly = field.borrow().perform_readonly_transformation();
                fields.replace_field(&name, readonly, true);
            }
        }
    }

    let mut msgs = vec![];
    // Create links back to the original object in the CMS
    match &copied {
        Some(copied) => {
            let link = format!(
                "<a class=\"cmsEditlink\" href=\"{}\">{}</a>",
                raw2xml(&framework::control::absolute_url(&record.absolute_base, &format!("admin/pages/edit/show/{}", copied.id()))),
                e.translate(&format!("{CLASS}.EditLink"), "edit")
            );
            msgs.push(e.t(
                &format!("{CLASS}.HEADERWITHLINK"),
                "This is a virtual page copying content from \"{title}\" ({link})",
                &[("title", raw2xml(&copied.get_field("Title").to_php_string())), ("link", link)],
            ));
        }
        None => {
            msgs.push(e.translate(&format!("{CLASS}.HEADER"), "This is a virtual page"));
            msgs.push(e.translate("SilverStripe\\CMS\\Model\\SiteTree.VIRTUALPAGEWARNING", "Please choose a linked page and save first in order to publish this page"));
        }
    }
    let copy_id = record.obj.get_field("CopyContentFromID").to_int();
    if copy_id != 0 && store.page_in_stage(copy_id, Stage::Live).is_none() {
        msgs.push(e.translate("SilverStripe\\CMS\\Model\\SiteTree.VIRTUALPAGEDRAFTWARNING", "Please publish the linked page in order to publish the virtual page"));
    }
    let message = format!("<div class=\"alert alert-info\">{}.</div>", msgs.join(". "));
    let _ = fields.add_field_to_tab("Root.Main", rc(LiteralField::new("VirtualPageMessage", &message)), Some("CopyContentFromID"));

    // allow_meta_overrides
    let note = e.translate(&format!("{CLASS}.OverrideNote"), "Overrides inherited value from the source");
    let mut custom_meta_description =
        TextareaField::new("CustomMetaDescription", Some(PhpValue::Str(e.translate(&format!("{CLASS}.db_CustomMetaDescription"), "Custom meta description"))), PhpValue::Null);
    custom_meta_description.base_mut().description = Some(note.clone());
    let _ = fields.add_field_to_tab("Root.Main", rc(custom_meta_description), Some("MetaDescription"));
    let mut custom_extra_meta =
        TextField::new("CustomExtraMeta", Some(PhpValue::Str(e.translate(&format!("{CLASS}.db_CustomExtraMeta"), "Custom extra meta"))), PhpValue::Null, None);
    custom_extra_meta.base_mut().description = Some(note);
    let _ = fields.add_field_to_tab("Root.Main", rc(custom_extra_meta), Some("ExtraMeta"));
}

/// VirtualPage::getField(): the virtualised fields of the record are read from the source page
pub fn virtualised_data(store: &DataStore, obj: &DataObject) -> Vec<(String, PhpValue)> {
    match VirtualPage::copy_content_from(store, obj).ok().flatten() {
        Some(copied) => VirtualPage::virtual_fields(&copied).into_iter().map(|f| {
            let v = copied.get_field(&f);
            (f, v)
        }).collect(),
        None => vec![],
    }
}
