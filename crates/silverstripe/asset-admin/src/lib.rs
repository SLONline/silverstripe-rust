//! silverstripe/asset-admin – the Files section.

pub mod batch_action;
pub mod controller;
pub mod exceptions;
pub mod extensions;
pub mod file_history;
pub mod helper;
pub mod forms;
pub mod model;

/// Register the CMS controllers and the LeftAndMain config of silverstripe/asset-admin
pub fn register() {
    admin::admin_controller::register(&controller::asset_admin_open::CLASS);
    admin::admin_controller::register(&controller::asset_admin::CLASS);
    framework::security::permission::register_provider(controller::asset_admin::provide_permissions);
    framework::security::permission::register_provider(controller::asset_admin::file_permissions);
    // _config/config.yml: Injector FileHandleField: UploadField
    framework::forms::file_handle_field::register(forms::upload_field::UploadField::create);
    framework::forms::form_scaffolder::register_has_one_scaffolder(assets::FOLDER_CLASS, scaffold_folder_has_one);
    framework::forms::form_scaffolder::register_relation_scaffolder(assets::FOLDER_CLASS, scaffold_folder_relation);
    // _config/config.yml: LeftAndMain extra_requirements_*
    admin::left_and_main::add_extra_requirements(
        &["silverstripe/asset-admin:client/dist/js/bundle.js"],
        &["silverstripe/asset-admin:client/dist/styles/bundle.css"],
        &["silverstripe/asset-admin:client/lang"],
    );
    // FileLinkTracking: the `FileTracking` many_many of every DataObject (findAllRelatedData())
    admin::related_data::register_through(admin::related_data::Through {
        component: "FileTracking",
        through_class: assets::shortcodes::file_link::CLASS,
        to: "Linked",
        to_class: assets::FILE_CLASS,
    });
    // _config/config.yml: UsedOnTable extensions (UsedOnTableExtension) and AssetAdminFile::updateCMSEditLink()
    // _config/config.yml: ModalController extensions
    admin::modal_controller::register_extension(&extensions::remote_file_modal_extension::EXTENSION);
    use admin::forms::used_on_table as used_on;
    used_on::register_excluded_class(assets::shortcodes::file_link::CLASS);
    used_on::register_excluded_class(framework::security::member::CLASS);
    used_on::register_data_object_filter(|o| !framework::orm::data_object_schema::DataObjectSchema::ancestry(o.class()).iter().any(|c| c == assets::FOLDER_CLASS));
    used_on::register_usage_record(assets::FILE_CLASS, &FileUsage);
    // the File methods of the archive (FileArchiveExtension) and history viewer
    versioned_admin::controllers::history_viewer_controller::register_record(assets::FILE_CLASS, &file_history::HISTORY);
}

/// The File methods of the usage table
struct FileUsage;
impl admin::forms::used_on_table::UsageRecord for FileUsage {
    /// AssetAdminFile::updateCMSEditLink(): Director::absoluteURL(AssetAdmin::getFileEditLink())
    fn cms_edit_link(&self, st: &admin::AdminRequest, record: &framework::orm::data_object::DataObject) -> Option<String> {
        let link = format!("admin/assets/show/{}/edit/{}", record.get_field("ParentID").to_int(), record.id());
        Some(framework::control::absolute_url(&st.req.absolute_base_url(), &link))
    }
}

/// Folder::scaffoldFormFieldForHasOne(): a TreeDropdownField of the folders (needs the request's store)
fn scaffold_folder_has_one(a: &framework::forms::form_scaffolder::HasOneArgs) -> Option<framework::forms::form_field::FieldRc> {
    let env = a.ctx.env.clone()?;
    let source = std::rc::Rc::new(forms::folder_tree_source::FolderTreeSource::with_store(env, a.ctx.e));
    Some(framework::forms::form_field::rc(framework::forms::tree_dropdown_field::TreeDropdownField::new(
        a.field_name,
        a.title.clone(),
        assets::FOLDER_CLASS,
        source,
    )))
}

/// Folder::scaffoldFormFieldForHasMany() / scaffoldFormFieldForManyMany(): a TreeMultiselectField of the folders
fn scaffold_folder_relation(a: &framework::forms::form_scaffolder::RelationArgs) -> Option<(framework::forms::form_field::FieldRc, bool)> {
    let env = a.ctx.env.clone()?;
    let source = std::rc::Rc::new(forms::folder_tree_source::FolderTreeSource::with_store(env, a.ctx.e));
    let field = framework::forms::tree_multiselect_field::TreeMultiselectField::new(a.relation_name, Some(a.title.clone()), assets::FOLDER_CLASS, source);
    Some((framework::forms::form_field::rc(field), false))
}
