//! `SilverStripe\AssetAdmin\Forms`

pub mod asset_form_factory;
pub mod file_form_factory;
pub mod file_history_form_factory;
pub mod file_search_form_factory;
pub mod folder_create_form_factory;
pub mod folder_form_factory;
pub mod folder_tree_source;
pub mod history_list_field;
pub mod image_form_factory;
pub mod move_form_factory;
pub mod preview_image_field;
pub mod remote_file_form_factory;
pub mod upload_field;

use std::rc::Rc;

use admin::admin_controller::AdminRequest;
use assets::image_manipulation::FileData;
use assets::FileEnv;
use framework::control::absolute_url;
use framework::orm::DataStore;
use framework::php_serialize::PhpValue;

use asset_form_factory::{AssetFormFactory, AssetRecord, Context};
use preview_image_field::PreviewRecord;

/// Image.asset_preview_width / asset_preview_height
pub const ASSET_PREVIEW: (i64, i64) = (930, 336);

/// The files of the request's data store as template / manipulation objects
pub struct AdminFileEnv(pub Rc<AdminRequest>);

impl FileEnv for AdminFileEnv {
    fn store(&self) -> &DataStore {
        &self.0.store
    }
}

/// AssetAdmin::getFormFactory(): by the record's class
pub fn get_form_factory(record: &AssetRecord) -> Box<dyn AssetFormFactory> {
    if record.is_folder() {
        Box::new(folder_form_factory::FolderFormFactory)
    } else if record.is_image() {
        Box::new(image_form_factory::ImageFormFactory::default())
    } else {
        Box::new(file_form_factory::FileFormFactory::default())
    }
}

/// the record as an image (ImageManipulation)
pub fn image_data(cx: &Context, record: &AssetRecord) -> Option<FileData> {
    Some(FileData::new(record.file.clone(), Rc::new(AdminFileEnv(cx.lam.st.clone()))))
}

/// File::get_icon_for_extension(): the framework app icon of the extension, its category or generic
fn icon_for_extension(store: &DataStore, e: &framework::view::Engine, ext: &str) -> PhpValue {
    let ext = ext.to_lowercase();
    let category = assets::get_app_category(&ext).unwrap_or("");
    for candidate in [ext.as_str(), category, "generic"] {
        let rel = format!("vendor/silverstripe/framework/client/images/app_icons/{candidate}_92.png");
        if store.base_path.join(&rel).is_file() {
            return PhpValue::Str(e.resource_url(&rel));
        }
    }
    PhpValue::Null
}

/// File::PreviewLink() / Image::PreviewLink() / Folder::getIcon()
fn preview_link(cx: &Context, record: &AssetRecord) -> PhpValue {
    file_preview_link(&cx.lam.st, cx.e(), &record.file)
}

/// File::PreviewLink() / Image::PreviewLink() / Folder::getIcon() of a file record (also a version record)
pub fn file_preview_link(st: &Rc<AdminRequest>, e: &framework::view::Engine, file: &assets::File) -> PhpValue {
    let store = &st.store;
    let is_image = file.is_image();
    if !file.can_view(store) {
        // File: null, Image: false
        return if is_image { PhpValue::Bool(false) } else { PhpValue::Null };
    }
    if file.is_folder() {
        return PhpValue::Str(e.resource_url("vendor/silverstripe/framework/client/images/app_icons/folder_icon_large.png"));
    }
    if is_image {
        let data = FileData::new(file.clone(), Rc::new(AdminFileEnv(st.clone())));
        if let Some(resized) = data.fit_max(ASSET_PREVIEW.0, ASSET_PREVIEW.1) {
            if resized.file_exists() {
                if let Some(url) = resized.url().filter(|u| !u.is_empty()) {
                    return PhpValue::Str(absolute_url(&st.req.absolute_base_url(), &url));
                }
            }
        }
    }
    icon_for_extension(store, e, &file.extension())
}

/// the values PreviewImageField::getSchemaStateDefaults() reads from the record
pub fn preview_record(cx: &Context, record: &AssetRecord) -> PreviewRecord {
    let store = cx.store();
    let obj = &record.obj;
    let url = if record.is_folder() { None } else { record.file.url_for(store, true) };
    PreviewRecord {
        id: record.file.id,
        parent_id: record.file.parent_id,
        url: url.map(PhpValue::Str).unwrap_or(PhpValue::Null),
        version: obj.get_field("Version").to_int(),
        exists: record.file.exists_record(&store.base_path),
        preview: preview_link(cx, record),
        category: if record.is_folder() { PhpValue::str("folder") } else { record.file.app_category().map(PhpValue::str).unwrap_or(PhpValue::Null) },
        file_filename: obj.get_field("FileFilename"),
        file_hash: obj.get_field("FileHash"),
        file_variant: obj.get_field("FileVariant"),
    }
}
