//! `SilverStripe\AssetAdmin\Forms\FolderFormFactory` – the edit form of a folder: "Folder name", the
//! restricted access flag as its specs.

use framework::forms::field_list::FieldList;
use framework::forms::form_field::rc;
use framework::forms::literal_field::LiteralField;
use framework::php_serialize::PhpValue;

use super::asset_form_factory::{build_file_status_icon, AssetFormFactory, AssetRecord, Context};

/// The PHP class name of FolderFormFactory.
pub const CLASS: &str = "SilverStripe\\AssetAdmin\\Forms\\FolderFormFactory";

/// `FolderFormFactory`.
#[derive(Default)]
pub struct FolderFormFactory;

impl AssetFormFactory for FolderFormFactory {
    /// FolderFormFactory::getFormFields(): the `updateFormFields` callback
    fn update_form_fields(&self, cx: &Context, fields: &FieldList) {
        let preview = fields.field_by_name("PreviewImage");
        if let Some(name) = fields.data_field_by_name("Name") {
            name.borrow_mut().set_title(PhpValue::Str(cx.t(&format!("{CLASS}.FOLDERNAME"), "Folder name")));
        }
        if let Some(p) = preview {
            p.borrow_mut().base_mut().add_extra_class("editor__file-preview--folder");
        }
        if let Some(record) = cx.record {
            fields.insert_after("TitleHeader", rc(LiteralField::new("FileSpecs", &get_status_markup(cx, record))), false);
            if let Some(group) = fields.field_by_name("AssetEditorHeaderFieldGroup") {
                group.borrow_mut().base_mut().add_extra_class("editor-header-folder");
            }
        }
    }
}

/// FolderFormFactory::getStatusMarkup()
fn get_status_markup(cx: &Context, record: &AssetRecord) -> String {
    if !record.file.has_restricted_access(cx.store()) {
        return String::new();
    }
    build_file_status_icon(&cx.t("SilverStripe\\Admin\\FileStatusIcon.ACCESS_RESTRICTED", "Restricted access"), "font-icon-user-lock")
}
