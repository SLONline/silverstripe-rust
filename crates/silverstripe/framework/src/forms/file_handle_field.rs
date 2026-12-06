//! `SilverStripe\Forms\FileHandleField` – the interface of the field that File::scaffoldFormFieldForHasOne()
//! creates through the Injector (`Injector::inst()->create(FileHandleField::class, $name, $title)`).
//!
//! The Injector service is registered by the module that implements it (silverstripe/asset-admin registers
//! its UploadField). Without one the framework default is FileField, which is not ported: [`create`] returns
//! None then.

use std::rc::Rc;
use std::sync::RwLock;

use super::form_field::FieldRc;
use crate::orm::DataStore;
use crate::php_serialize::PhpValue;
use crate::view::Engine;

/// The data store of the request, for the field's queries of the files (the encoded items)
pub trait StoreHolder {
    /// The request's data store.
    fn store(&self) -> &DataStore;
}

/// What the field needs of the record and the assets store, which the framework forms cannot query
#[derive(Clone, Default)]
pub struct FileHandleContext {
    /// `$record->hasOneComponent($name)`: the field is a has_one (no multiple upload)
    pub has_one: bool,
    /// The IDs of the files of the relation that exist and can be viewed (FileUploadReceiver::setValue())
    pub file_ids: Vec<i64>,
    /// `Folder::find_or_make($folderName)->ID` of the upload folder (Upload.uploads_folder), 0 if none
    pub folder_id: i64,
    /// `$field->setAllowedMaxFileNumber()` when the field has that method
    pub allowed_max_file_number: Option<i64>,
    /// the request's data store (None: the selected files are not encoded)
    pub env: Option<Rc<dyn StoreHolder>>,
}

/// The constructor of the FileHandleField service: `($name, $title, $context)` (the engine: resource URLs)
pub type FileHandleFieldFactory = fn(&str, Option<PhpValue>, FileHandleContext, &Engine) -> FieldRc;

static FACTORY: RwLock<Option<FileHandleFieldFactory>> = RwLock::new(None);

/// Injector config: `SilverStripe\Forms\FileHandleField: class: ...`
pub fn register(factory: FileHandleFieldFactory) {
    *FACTORY.write().unwrap() = Some(factory);
}

/// `Injector::inst()->create(FileHandleField::class, $name, $title)`
pub fn create(name: &str, title: Option<PhpValue>, context: FileHandleContext, e: &Engine) -> Option<FieldRc> {
    FACTORY.read().unwrap().map(|f| f(name, title, context, e))
}

/// File::scaffoldFormFieldForHasOne(): the FileHandleField of a has_one, limited to one file
pub fn scaffold_for_has_one(relation_name: &str, title: Option<PhpValue>, mut context: FileHandleContext, e: &Engine) -> Option<FieldRc> {
    context.has_one = true;
    context.allowed_max_file_number = Some(1);
    create(relation_name, title, context, e)
}
