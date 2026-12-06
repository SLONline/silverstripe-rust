//! `SilverStripe\CMS\Model\RedirectorPage` – the write side: its DataObject config and the
//! syncLinkTracking() override (HasBrokenLink from the redirection target); its getCMSFields().

use framework::orm::data_list::DataList;
use framework::orm::data_object::{DataObject, DataObjectHooks, OrmError};
use framework::orm::data_object_schema::{ClassSpec, Lit};
use framework::orm::{DataStore, Stage};
use framework::php_serialize::PhpValue;
use crate::model::SiteTreeStore;

/// The PHP class name of RedirectorPage.
pub const CLASS: &str = "SilverStripe\\CMS\\Model\\RedirectorPage";

/// The DataObject config of the class (the write side).
pub static SPEC: ClassSpec = ClassSpec {
    class: CLASS,
    parent: "Page",
    table_name: Some("RedirectorPage"),
    db: &[("RedirectionType", "Enum('Internal,External,File','Internal')"), ("ExternalURL", "Varchar(2083)")],
    has_one: &[("LinkTo", super::site_tree::CLASS), ("LinkToFile", "SilverStripe\\Assets\\File")],
    has_many: &[],
    defaults: &[("RedirectionType", Lit::Str("Internal"))],
    extensions: &[],
    cascade_deletes: &[],
    many_many: &[],
    belongs_many_many: &[],
    many_many_through: &[],
};

/// The RedirectorPage ORM hooks.
pub struct RedirectorPage;

impl RedirectorPage {
    /// RedirectorPage::redirectionLink(): the external URL, the file URL, or the link of the target page
    /// (its regular link when the target is a redirector itself); None for a missing or self target
    pub fn redirection_link(st: &DataStore, rec: &crate::model::SiteTree) -> Option<String> {
        match rec.redirection_type.as_deref() {
            Some("External") => rec.external_url.clone().filter(|u| !u.is_empty()),
            Some("File") => assets::File::by_id(st, rec.link_to_file_id).and_then(|f| f.url_for(st, false)),
            _ => {
                let target = st.page_by_id(rec.link_to_id)?;
                if target.id == rec.id {
                    None
                } else if target.is_redirector() {
                    Some(crate::view::PageData::regular_link(st, &target, None))
                } else {
                    Some(crate::view::PageData::link(st, &target, None))
                }
            }
        }
    }

    /// syncLinkTracking()
    fn sync_link_tracking(ds: &DataStore, obj: &mut DataObject) -> Result<(), OrmError> {
        let broken = |class: &str, id: PhpValue| -> Result<bool, OrmError> {
            if !id.truthy() {
                return Ok(true);
            }
            Ok(DataList::create(class).in_stage(Stage::Draft).filter("ID", id).count(ds)? == 0)
        };
        let broken = match obj.get_str("RedirectionType").as_str() {
            "Internal" => broken(super::site_tree::CLASS, obj.get_field("LinkToID"))?,
            "File" => {
                // File is not a registered DataObject class in the Rust ORM yet: count the draft table
                let id = obj.get_field("LinkToFileID");
                if !id.truthy() {
                    true
                } else {
                    let n = ds.prepared("SELECT COUNT(*) FROM \"File\" WHERE \"ID\" = ?", &[id])?;
                    n.first().and_then(|r| r.first()).is_none_or(|(_, v)| v.to_int() == 0)
                }
            }
            _ => false,
        };
        obj.set(ds, "HasBrokenLink", PhpValue::Bool(broken));
        Ok(())
    }
}

impl DataObjectHooks for RedirectorPage {
    fn method(&self, ds: &DataStore, obj: &mut DataObject, name: &str) -> Option<Result<(), OrmError>> {
        (name == "syncLinkTracking").then(|| Self::sync_link_tracking(ds, obj))
    }
}

/// The FormScaffolder fields of RedirectorPage (scaffold_cms_fields_settings): RedirectionType and Content are
/// ignored, ExternalURL is an UrlField, the has_one fields are scaffolded by their classes
/// (SiteTree::scaffoldFormFieldForHasOne(): a TreeDropdownField, File::scaffoldFormFieldForHasOne(): the
/// FileHandleField)
pub fn scaffold_fields(
    record: &super::site_tree_cms_fields::SiteTreeRecord,
    e: &framework::view::Engine,
) -> (&'static [&'static str], Vec<framework::forms::form_field::FieldRc>) {
    use framework::forms::file_handle_field::{self, FileHandleContext};
    use framework::forms::form_field::rc;
    use framework::forms::tree_dropdown_field::{TreeDropdownField, TreeDropdownSource};
    use framework::forms::url_field::UrlField;
    use std::rc::Rc;

    let store = &record.st.store;
    let mut fields = vec![];
    // db: ExternalURL
    let title = e.translate(&format!("{CLASS}.db_ExternalURL"), "External URL");
    fields.push(rc(UrlField::new("ExternalURL", Some(PhpValue::Str(title)), PhpValue::Null, None)));
    // has_one: LinkTo
    let singular = crate::controllers::cms_main::i18n_singular_name(e, super::site_tree::CLASS);
    let source: Rc<dyn TreeDropdownSource> = Rc::new(crate::forms::cms_main_add_form::SiteTreeSource {
        env: Rc::new(crate::model::site_tree_cms_fields::AdminStore(record.st.clone())),
        search_or_choose: e.t("SilverStripe\\Forms\\DropdownField.SEARCH_OR_CHOOSE_MODEL", "(Search or choose {name})", &[("name", singular)]),
    });
    let title = e.translate(&format!("{CLASS}.has_one_LinkTo"), "Link to");
    fields.push(rc(TreeDropdownField::new("LinkToID", Some(PhpValue::Str(title)), super::site_tree::CLASS, source)));
    // has_one: LinkToFile – FileUploadReceiver::setValue(null, $record) reads `$record->LinkToFile()` if it
    // exists; the upload folder is Upload.uploads_folder
    let file_id = record.obj.get_field("LinkToFileID").to_int();
    let exists = |sql: &str, params: &[PhpValue]| -> Option<i64> {
        store.prepared(sql, params).ok()?.first().and_then(|r| r.first()).map(|(_, v)| v.to_int())
    };
    // the items that are in the database and can be viewed
    let file_ids = assets::File::by_id(store, file_id).filter(|f| f.can_view(store)).map(|f| f.id).into_iter().collect();
    // Folder::find_or_make('Uploads') (an existing folder; it is not created here)
    let folder_id = exists(
        "SELECT \"ID\" FROM \"File\" WHERE \"ClassName\" = ? AND \"Name\" = ? AND \"ParentID\" = 0 ORDER BY \"ID\" LIMIT 1",
        &[PhpValue::str("SilverStripe\\Assets\\Folder"), PhpValue::str("Uploads")],
    )
    .unwrap_or(0);
    let title = e.translate(&format!("{CLASS}.has_one_LinkToFile"), "Link to file");
    let env: Rc<dyn file_handle_field::StoreHolder> = Rc::new(crate::model::site_tree_cms_fields::AdminStore(record.st.clone()));
    let context = FileHandleContext { file_ids, folder_id, env: Some(env), ..Default::default() };
    if let Some(field) = file_handle_field::scaffold_for_has_one("LinkToFile", Some(PhpValue::Str(title)), context, e) {
        fields.push(field);
    }
    (&["RedirectionType", "Content"], fields)
}

/// RedirectorPage::getCMSFields(): no metadata, the redirection type before the external URL
pub fn get_cms_fields(_record: &super::site_tree_cms_fields::SiteTreeRecord, fields: &framework::forms::field_list::FieldList, e: &framework::view::Engine) {
    use framework::forms::form_field::rc;
    use framework::forms::header_field::HeaderField;
    use framework::forms::optionset_field::OptionsetField;
    use framework::forms::url_field::UrlField;

    // Remove all metadata fields, does not apply for redirector pages
    fields.remove_by_name("Metadata", false);
    if let Some(field) = fields.data_field_by_name("ExternalURL") {
        if let Some(url) = field.borrow_mut().as_any_mut().downcast_mut::<UrlField>() {
            url.set_allow_relative_protocol(Some(true));
        }
    }
    let header = HeaderField::new(
        "RedirectorDescHeader",
        Some(PhpValue::Str(e.translate(&format!("{CLASS}.HEADER"), "This page will redirect users to another page"))),
        2,
    );
    let source = PhpValue::assoc(vec![
        ("Internal", PhpValue::Str(e.translate(&format!("{CLASS}.REDIRECTTOPAGE"), "A page on your website"))),
        ("External", PhpValue::Str(e.translate(&format!("{CLASS}.REDIRECTTOEXTERNAL"), "Another website"))),
        ("File", PhpValue::Str(e.translate(&format!("{CLASS}.REDIRECTTOFILE"), "A file on your website"))),
    ]);
    let redirection_type = OptionsetField::new(
        "RedirectionType",
        Some(PhpValue::Str(e.translate(&format!("{CLASS}.db_RedirectionType"), "Redirection type"))),
        source,
        PhpValue::str("Internal"),
    );
    let _ = fields.add_fields_to_tab("Root.Main", vec![rc(header), rc(redirection_type)], Some("ExternalURL"));
}
