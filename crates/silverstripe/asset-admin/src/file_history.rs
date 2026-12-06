//! The File methods versioned-admin calls on a version record (HistoryRecord): canView(), canEdit(),
//! getCMSFields() (File::getCMSFields(): Preview, Title, Name, Filename), the CMSPreviewable navigator (File::PreviewLink()),
//! CMSEditLink() (AssetAdminFile::updateCMSEditLink()) – for the archived Files list of ArchiveAdmin
//! (FileArchiveExtension) and its item view / restore.

use std::rc::Rc;

use admin::admin_controller::AdminRequest;
use admin::left_and_main::EditFormRecord;
use admin::navigator::silver_stripe_navigator_item::NavigatorRecord;
use framework::forms::field_list::FieldList;
use framework::forms::form_field::rc;
use framework::forms::html_readonly_field::HTMLReadonlyField;
use framework::forms::text_field::TextField;
use framework::orm::data_object::DataObject;
use framework::orm::Stage;
use framework::php_serialize::PhpValue;
use framework::view::html::HTML;
use framework::view::render::Renderer;
use framework::view::Engine;
use versioned_admin::controllers::history_viewer_controller::HistoryRecord;

const FILE: &str = "SilverStripe\\Assets\\File";

/// The File record methods of the history viewer (registered with versioned-admin).
pub struct FileHistory;

/// The registered instance.
pub static HISTORY: FileHistory = FileHistory;

/// The read model of a version record
fn version_file(record: &DataObject) -> assets::File {
    let opt = |k: &str| match record.get_field(k) {
        PhpValue::Null => None,
        v => Some(v.to_php_string()),
    };
    assets::File {
        id: record.id(),
        class_name: record.class().to_string(),
        name: opt("Name"),
        title: opt("Title"),
        filename: opt("FileFilename"),
        hash: opt("FileHash"),
        parent_id: record.get_field("ParentID").to_int(),
        can_view_type: opt("CanViewType"),
        version: record.get_field("Version").to_int(),
        can_edit_type: opt("CanEditType"),
        last_edited: opt("LastEdited"),
        created: opt("Created"),
    }
}

impl HistoryRecord for FileHistory {
    fn can_view(&self, st: &AdminRequest, record: &DataObject) -> bool {
        version_file(record).can_view(&st.store)
    }

    fn can_edit(&self, st: &AdminRequest, record: &DataObject) -> bool {
        version_file(record).can_edit(&st.store)
    }

    /// File::canCreate() without a Parent context: FILE_EDIT_ALL
    fn can_create(&self, st: &AdminRequest, _record: &DataObject) -> bool {
        st.member.as_deref().is_some_and(|m| m.check(&[assets::EDIT_ALL]))
    }

    /// File has no AbsoluteLink()
    fn absolute_link(&self, _st: &AdminRequest, _record: &DataObject) -> Option<String> {
        None
    }

    fn version_record(&self, st: &Rc<AdminRequest>, record: &DataObject) -> Option<Box<dyn EditFormRecord>> {
        Some(Box::new(FileVersionRecord { st: st.clone(), obj: record.clone(), file: version_file(record), preview: Default::default() }))
    }

    /// AssetAdminFile::updateCMSEditLink(): AssetAdmin::getFileEditLink()
    fn cms_edit_link(&self, record: &DataObject) -> Option<String> {
        Some(format!("admin/assets/show/{}/edit/{}", record.get_field("ParentID").to_int(), record.id()))
    }

    /// AssetAdminFile::updateCMSEditLink(): Director::absoluteURL(AssetAdmin::getFileEditLink())
    fn cms_edit_link_in(&self, st: &AdminRequest, record: &DataObject) -> Option<String> {
        Some(framework::control::absolute_url(&st.req.absolute_base_url(), &self.cms_edit_link(record)?))
    }

    /// i18n_singular_name() of the File classes
    fn i18n_singular_name(&self, engine: &Engine, class: &str) -> String {
        let default = match class.rsplit('\\').next().unwrap_or(class) {
            "Image" => "Image",
            "Folder" => "Folder",
            _ => "File",
        };
        engine.translate(&format!("{class}.SINGULARNAME"), default)
    }
}

/// A File version record as the archive's ItemEditForm reads it
struct FileVersionRecord {
    st: Rc<AdminRequest>,
    obj: DataObject,
    file: assets::File,
    /// PreviewLink(), computed with getCMSFields() (the navigator has no Engine)
    preview: std::cell::RefCell<Option<String>>,
}

impl FileVersionRecord {
    /// PreviewLink() as a string ('' for null / false)
    fn preview_link(&self, e: &Engine) -> String {
        if let Some(l) = self.preview.borrow().as_ref() {
            return l.clone();
        }
        let link = match crate::forms::file_preview_link(&self.st, e, &self.file) {
            PhpValue::Str(s) => s,
            _ => String::new(),
        };
        *self.preview.borrow_mut() = Some(link.clone());
        link
    }
}

impl EditFormRecord for FileVersionRecord {
    fn id(&self) -> i64 {
        self.file.id
    }
    fn can_view(&self) -> bool {
        self.file.can_view(&self.st.store)
    }
    fn can_edit(&self) -> bool {
        self.file.can_edit(&self.st.store)
    }
    fn can_delete(&self) -> bool {
        self.file.can_delete(&self.st.store)
    }

    /// File::getCMSFields()
    fn get_cms_fields(&self, r: &Renderer) -> FieldList {
        let e = r.engine;
        let title = self.file.title.clone().unwrap_or_default();
        let image = HTML::create_tag(
            "img",
            &[("src", PhpValue::Str(self.preview_link(e))), ("alt", PhpValue::Str(title)), ("class", PhpValue::str("d-block mx-auto"))],
            None,
        );
        let mut path = TextField::new("Filename", Some(PhpValue::Str(e.translate(&format!("{FILE}.PATH"), "Path"))), PhpValue::Null, None);
        path.form_field.readonly = true;
        FieldList::new(vec![
            rc(HTMLReadonlyField::new("IconFull", Some(PhpValue::Str(e.translate(&format!("{FILE}.PREVIEW"), "Preview"))), PhpValue::Str(image))),
            rc(TextField::new("Title", Some(PhpValue::Str(e.translate(&format!("{FILE}.db_Title"), "Title"))), PhpValue::Null, None)),
            rc(TextField::new("Name", Some(PhpValue::Str(e.translate(&format!("{FILE}.db_Filename"), "Filename"))), PhpValue::Null, None)),
            rc(path),
        ])
    }

    /// DataObject::getCMSActions(): none
    fn get_cms_actions(&self, _r: &Renderer) -> FieldList {
        FieldList::new(vec![])
    }

    /// the record's fields, Filename = getFilename()
    fn load_data(&self) -> PhpValue {
        let rec = self.obj.record();
        let mut data: Vec<(&str, PhpValue)> = rec.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
        data.push(("Filename", self.obj.get_field("FileFilename")));
        PhpValue::assoc(data)
    }

    /// File implements CMSPreviewable
    fn navigator_record(&self) -> Option<Rc<dyn NavigatorRecord>> {
        let store = &self.st.store;
        // Versioned::get_latest_version()->LastEdited: the latest version that is not a deletion
        let archive_date = store
            .prepared(
                "SELECT `LastEdited` FROM `File_Versions` WHERE `RecordID` = ? AND `WasDeleted` = 0 ORDER BY `Version` DESC LIMIT 1",
                &[PhpValue::Int(self.file.id)],
            )
            .ok()
            .and_then(|rows| rows.into_iter().next())
            .and_then(|row| row.into_iter().find(|(k, _)| k == "LastEdited").map(|(_, v)| v.to_php_string()))
            .unwrap_or_else(|| self.file.last_edited.clone().unwrap_or_default());
        Some(Rc::new(FileNavigatorRecord {
            class_name: self.file.class_name.clone(),
            id: self.file.id,
            parent_id: self.file.parent_id,
            preview_link: self.preview.borrow().clone().unwrap_or_default(),
            on_draft: self.file.is_on_draft(store),
            on_live: self.file.is_published(store),
            archive_date,
        }))
    }
}

/// File as a CMSPreviewable record of SilverStripeNavigator
struct FileNavigatorRecord {
    class_name: String,
    id: i64,
    parent_id: i64,
    preview_link: String,
    on_draft: bool,
    on_live: bool,
    archive_date: String,
}

impl NavigatorRecord for FileNavigatorRecord {
    fn class_name(&self) -> String {
        self.class_name.clone()
    }
    fn has_versioned(&self) -> bool {
        true
    }
    fn has_stages(&self) -> bool {
        true
    }
    fn preview_link(&self) -> Option<String> {
        Some(self.preview_link.clone())
    }
    fn stage_preview_link(&self, stage: Stage) -> Option<Option<String>> {
        let exists = match stage {
            Stage::Draft => self.on_draft,
            Stage::Live => self.on_live,
        };
        exists.then(|| Some(self.preview_link.clone()))
    }
    fn absolute_link(&self) -> Option<String> {
        None
    }
    fn is_archived(&self) -> bool {
        !self.on_draft && !self.on_live
    }
    fn is_redirector_page(&self) -> bool {
        false
    }
    /// File sets none of show_stage_link / show_live_link / show_unversioned_preview_link
    fn config_flag(&self, _name: &str) -> bool {
        false
    }
    fn archive_date(&self) -> String {
        self.archive_date.clone()
    }
    fn cms_edit_link(&self) -> Option<String> {
        Some(format!("admin/assets/show/{}/edit/{}", self.parent_id, self.id))
    }
}
