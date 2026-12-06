//! `SilverStripe\AssetAdmin\Forms\FolderCreateFormFactory` – the form creating a folder in a parent folder
//! (context `ParentID`): the folder form without a record, a mock folder preview, the hidden ParentID and the
//! "Create" action instead of "Save" (and no delete action).

use framework::forms::field_list::FieldList;
use framework::forms::form_action::FormAction;
use framework::forms::form_field::{rc, FieldRc};
use framework::forms::hidden_field::HiddenField;
use framework::php_serialize::PhpValue;

use super::asset_form_factory::{AssetFormFactory, Context};
use super::folder_form_factory::FolderFormFactory;
use super::preview_image_field::PreviewImageField;

/// The PHP class name of FolderCreateFormFactory.
pub const CLASS: &str = "SilverStripe\\AssetAdmin\\Forms\\FolderCreateFormFactory";

/// `FolderCreateFormFactory`.
pub struct FolderCreateFormFactory {
    /// `$context['ParentID']`
    pub parent_id: PhpValue,
}

impl AssetFormFactory for FolderCreateFormFactory {
    /// FolderCreateFormFactory::getFormFields(): its `beforeExtending('updateFormFields')` callback, then
    /// FolderFormFactory's
    fn update_form_fields(&self, cx: &Context, fields: &FieldList) {
        // a new Folder: File::PreviewLink() (canView() of an unsaved record is the default permission) is
        // Folder::getIcon()
        let preview_link = cx.e().resource_url("vendor/silverstripe/framework/client/images/app_icons/folder_icon_large.png");
        let mut preview = PreviewImageField::new("PreviewImage", &framework::control::join_links(&[&cx.lam.class.link(""), "api/uploadFile"]));
        preview.form_field.add_extra_class("editor__file-preview");
        preview.form_field.add_extra_class("editor__file-preview--folder");
        let preview = rc(preview);
        preview.borrow_mut().as_dyn_mut().set_schema_state(&PhpValue::assoc(vec![(
            "data",
            PhpValue::assoc(vec![("mock", PhpValue::Bool(true)), ("preview", PhpValue::Str(preview_link)), ("category", PhpValue::str("folder"))]),
        )]));
        fields.insert_after("TitleHeader", preview, false);
        fields.push(rc(HiddenField::new("ParentID", None, self.parent_id.clone())));

        if let Some(title) = fields.field_by_name("AssetEditorHeaderFieldGroup.TitleHeader") {
            let folder = cx.t(&format!("{}.SINGULARNAME", assets::FOLDER_CLASS), "Folder");
            let new_title = cx.e().t("SilverStripe\\AssetAdmin\\Controller\\AssetAdmin.NewFile", "New {file}", &[("file", folder)]);
            title.borrow_mut().set_title(PhpValue::Str(new_title));
        }
        FolderFormFactory.update_form_fields(cx, fields);
    }

    /// FolderCreateFormFactory::getSaveAction()
    fn get_save_action(&self, cx: &Context) -> Option<FieldRc> {
        let mut action = FormAction::new("createfolder", &cx.t(&format!("{CLASS}.CREATE"), "Create"));
        action.icon = Some("plus-circled".into());
        let action = rc(action);
        action.borrow_mut().as_dyn_mut().set_schema_data(&PhpValue::assoc(vec![("data", PhpValue::assoc(vec![("buttonStyle", PhpValue::str("primary"))]))]));
        Some(action)
    }

    /// FolderCreateFormFactory::getDeleteAction() is null: the popover has no actions
    fn get_popover_actions(&self, _cx: &Context) -> Vec<FieldRc> {
        vec![]
    }
}
