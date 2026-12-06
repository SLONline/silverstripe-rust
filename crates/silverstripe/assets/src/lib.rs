//! silverstripe/assets – File / Image records, the public asset store and shortcode providers.

pub mod asset_control_extension;
pub mod asset_manipulation_list;
pub mod conversion;
pub mod dev;
pub mod file;
pub mod file_id;
pub mod file_finder;
pub mod file_name_filter;
pub mod filesystem;
pub mod folder;
pub mod flysystem;
pub mod gd;
pub mod image;
pub mod image_manipulation;
pub mod shortcodes;
pub mod storage;
pub mod store;
pub mod upload;
pub mod upload_validator;
pub mod util;

use std::path::{Path, PathBuf};

use sea_query::{Alias, Expr, ExprTrait, Query};

use framework::orm::{get_i64, get_str, DataStore, Stage};

pub use image_manipulation::{FileData, FileEnv};
pub use store::{AssetStore, Visibility};

/// Register the ORM classes and DataObject extensions of silverstripe/assets (after Versioned)
pub fn register_orm() {
    use framework::orm::data_object_schema::register_class;
    shortcodes::file_link_tracking::register();
    // _config.php: the parser which only regenerates shortcodes
    framework::view::parsers::shortcode_parser::register_named("regenerator", "image", shortcodes::regenerate_image);
    framework::orm::data_object_schema::register_extension(asset_control_extension::CLASS, &asset_control_extension::AssetControlExtension);
    register_class(&file::SPEC, &file::HOOKS);
    register_class(&folder::SPEC, &folder::HOOKS);
    register_class(&image::SPEC, &image::HOOKS);
    versioned::permissions::register(FILE_CLASS, &FilePermissions);
    framework::forms::form_scaffolder::register_has_one_scaffolder(FILE_CLASS, scaffold_has_one);
    framework::forms::form_scaffolder::register_relation_scaffolder(FILE_CLASS, scaffold_relation);
    framework::forms::upload_receiver::register(&upload::FormUploadHandler);
    framework::view::requirements_backend::set_asset_handler_factory(flysystem::generated_assets::requirements_asset_handler);
    // _config/filetracking.yml: FileLinkTracking, the `FileTracking` many_many of every DataObject
    framework::orm::data_object_schema::register_data_object_many_many_through(framework::orm::data_object_schema::ThroughSpec {
        name: "FileTracking",
        through: shortcodes::file_link::CLASS,
        from: "Parent",
        to: "Linked",
    });
    framework::forms::form_scaffolder::register_data_object_many_many("FileTracking", FILE_CLASS);
}

/// File::scaffoldFormFieldForHasMany() / scaffoldFormFieldForManyMany(): the FileHandleField as a multi
/// upload in the main tab, else the GridField
fn scaffold_relation(a: &framework::forms::form_scaffolder::RelationArgs) -> Option<(framework::forms::form_field::FieldRc, bool)> {
    use framework::forms::file_handle_field::{self, FileHandleContext};
    let context = FileHandleContext { env: a.ctx.env.clone(), ..Default::default() };
    match file_handle_field::create(a.relation_name, Some(a.title.clone()), context, a.ctx.e) {
        Some(field) => Some((field, false)),
        None => Some(framework::forms::form_scaffolder::default_relation_field(a)),
    }
}

/// File::scaffoldFormFieldForHasOne() (Image: the same; its allowed file categories are an UploadField
/// setting the FileHandleContext does not carry): the FileHandleField of the relation, one file
fn scaffold_has_one(a: &framework::forms::form_scaffolder::HasOneArgs) -> Option<framework::forms::form_field::FieldRc> {
    use framework::forms::file_handle_field::{self, FileHandleContext};
    use framework::php_serialize::PhpValue;
    let store = a.ctx.ds;
    let file_id = a.owner.get_field(a.field_name).to_int();
    // FileUploadReceiver::setValue(null, $record): the related file if it exists and can be viewed
    let file_ids = File::by_id(store, file_id).filter(|f| f.can_view(store)).map(|f| f.id).into_iter().collect();
    // Folder::find_or_make(Upload.uploads_folder) of an existing folder
    let folder_id = store
        .prepared(
            "SELECT \"ID\" FROM \"File\" WHERE \"ClassName\" = ? AND \"Name\" = ? AND \"ParentID\" = 0 ORDER BY \"ID\" LIMIT 1",
            &[PhpValue::str(FOLDER_CLASS), PhpValue::str("Uploads")],
        )
        .ok()
        .and_then(|r| r.first().and_then(|r| r.first()).map(|(_, v)| v.to_int()))
        .unwrap_or(0);
    // the field is created without the record: it does not know the relation is a has_one
    let context = FileHandleContext { file_ids, folder_id, allowed_max_file_number: Some(1), env: a.ctx.env.clone(), ..Default::default() };
    file_handle_field::create(a.relation_name, a.title.clone(), context, a.ctx.e)
}

/// TaskRunner registration of the module's BuildTasks
pub fn register_tasks() {
    framework::dev::task_runner::TaskRunner::register(|| Box::new(dev::tasks::intervention_backend_cache_flush_task::InterventionBackendCacheFlushTask));
}

/// The PHP class name of Image.
pub const IMAGE_CLASS: &str = "SilverStripe\\Assets\\Image";
/// The PHP class name of Folder.
pub const FOLDER_CLASS: &str = "SilverStripe\\Assets\\Folder";
/// The PHP class name of File.
pub const FILE_CLASS: &str = "SilverStripe\\Assets\\File";
/// File::EDIT_ALL
pub const EDIT_ALL: &str = "FILE_EDIT_ALL";

/// A File (or Image, Folder) record
#[derive(Clone, Debug, Default)]
pub struct File {
    /// `ID`
    pub id: i64,
    /// `ClassName`
    pub class_name: String,
    /// `Name`
    pub name: Option<String>,
    /// `Title`
    pub title: Option<String>,
    /// `FileFilename`
    pub filename: Option<String>,
    /// `FileHash`
    pub hash: Option<String>,
    /// `ParentID`
    pub parent_id: i64,
    /// `CanViewType`
    pub can_view_type: Option<String>,
    /// `Version`
    pub version: i64,
    /// `CanEditType`
    pub can_edit_type: Option<String>,
    /// `LastEdited`
    pub last_edited: Option<String>,
    /// `Created`
    pub created: Option<String>,
}

/// The columns of a File record
pub const FILE_COLUMNS: &[&str] =
    &["ID", "ClassName", "Name", "Title", "FileFilename", "FileHash", "ParentID", "CanViewType", "Version", "CanEditType", "LastEdited", "Created"];

impl File {
    /// `File::get()->byID($id)` on the current stage of the store
    pub fn by_id(store: &DataStore, id: i64) -> Option<File> {
        Self::by_id_in(store, store.stage, id)
    }

    /// `File::get()->byID($id)` on a given stage
    pub fn by_id_in(store: &DataStore, stage: Stage, id: i64) -> Option<File> {
        if id <= 0 {
            return None;
        }
        let t = Alias::new(format!("File{}", stage.suffix()));
        let q = Query::select()
            .columns(FILE_COLUMNS.iter().map(|c| Alias::new(*c)))
            .from(t)
            .and_where(Expr::col(Alias::new("ID")).eq(id))
            .limit(1)
            .to_owned();
        Self::query(store, &q).into_iter().next()
    }

    /// The Files a select of the File columns returns
    pub fn query(store: &DataStore, q: &sea_query::SelectStatement) -> Vec<File> {
        store
            .rows(q)
            .iter()
            .map(|r| File {
                id: get_i64(r, "ID"),
                class_name: get_str(r, "ClassName").unwrap_or_default(),
                name: get_str(r, "Name"),
                title: get_str(r, "Title"),
                filename: get_str(r, "FileFilename"),
                hash: get_str(r, "FileHash"),
                parent_id: get_i64(r, "ParentID"),
                can_view_type: get_str(r, "CanViewType"),
                version: get_i64(r, "Version"),
                can_edit_type: get_str(r, "CanEditType"),
                last_edited: get_str(r, "LastEdited"),
                created: get_str(r, "Created"),
            })
            .collect()
    }

    /// File::canView() for the store's viewer on the current stage
    pub fn can_view(&self, store: &DataStore) -> bool {
        self.can_view_in(store, store.stage)
    }

    /// File::canView(): Versioned::canView() (draft versions need non_live_permissions), ADMIN,
    /// then InheritedPermissions up the folder tree (root default: anyone)
    pub fn can_view_in(&self, store: &DataStore, stage: Stage) -> bool {
        if stage == Stage::Draft && self.id > 0 {
            let q = Query::select()
                .column(Alias::new("Version"))
                .from(Alias::new("File_Live"))
                .and_where(Expr::col(Alias::new("ID")).eq(self.id))
                .limit(1)
                .to_owned();
            let live = store.rows(&q).first().map(|r| get_i64(r, "Version"));
            if live != Some(self.version) && !store.viewer.as_ref().is_some_and(|m| m.check(versioned::versioned::NON_LIVE_PERMISSIONS)) {
                return false;
            }
        }
        if store.viewer.as_ref().is_some_and(|m| m.has_permission(&["ADMIN"])) {
            return true;
        }
        let mut cur = self.clone();
        for _ in 0..64 {
            match cur.can_view_type.as_deref().unwrap_or("") {
                "Inherit" if cur.parent_id > 0 => match File::by_id_in(store, stage, cur.parent_id) {
                    Some(p) => cur = p,
                    None => return false,
                },
                "Inherit" | "" | "Anyone" => return true,
                ty => return store.can_view_type(ty, "File", "FileID", cur.id),
            }
        }
        false
    }

    /// `Member::actAs(null, fn () => $record->canView())` for a record of a stage (AssetControlExtension):
    /// InheritedPermissions up the folder tree; only "Anyone" (or inheriting it from the root) is viewable
    pub fn anonymous_can_view(&self, store: &DataStore, stage: Stage) -> bool {
        let mut cur = self.clone();
        for _ in 0..64 {
            match cur.can_view_type.as_deref().unwrap_or("") {
                "Inherit" if cur.parent_id > 0 => match File::by_id_in(store, stage, cur.parent_id) {
                    Some(p) => cur = p,
                    None => return false,
                },
                "Inherit" | "" | "Anyone" => return true,
                _ => return false,
            }
        }
        false
    }

    /// The asset store tuple (Filename, Hash)
    pub fn tuple(&self) -> Option<(&str, &str)> {
        Some((self.filename.as_deref().filter(|f| !f.is_empty())?, self.hash.as_deref().unwrap_or("")))
    }

    /// Whether the record is an Image.
    pub fn is_image(&self) -> bool {
        self.class_name == IMAGE_CLASS
    }

    /// Path of the file in the asset store (public or protected)
    pub fn public_path(&self, base: &Path) -> Option<PathBuf> {
        let (f, h) = self.tuple()?;
        let store = AssetStore::new(base);
        match store.locate(f, h, "") {
            Some((id, v, _)) => Some(store.path(v, &id)),
            None => Some(store.public.join(f)),
        }
    }

    /// `File::exists()` – record with an existing file in the store
    pub fn exists(&self, base: &Path) -> bool {
        self.tuple().is_some_and(|(f, h)| AssetStore::new(base).exists(f, h, ""))
    }

    /// `File::getURL()` – `$grant` is forced on when the viewer can view the file
    pub fn url_for(&self, store: &DataStore, grant: bool) -> Option<String> {
        let (f, h) = self.tuple()?;
        let assets = AssetStore::new(&store.base_path);
        if !assets.exists(f, h, "") {
            return None;
        }
        let grant = grant || self.can_view(store);
        Some(assets.get_as_url(f, h, "", grant))
    }

    /// `File::getExtension()` – pathinfo($name, PATHINFO_EXTENSION)
    pub fn extension(&self) -> String {
        let name = self.name.as_deref().unwrap_or("");
        let base = name.rsplit('/').next().unwrap_or("");
        match base.rfind('.') {
            Some(i) => base[i + 1..].to_string(),
            None => String::new(),
        }
    }

    /// `File::getSize()` – None when the size is 0/unknown (PHP false)
    pub fn size(&self, base: &Path) -> Option<String> {
        let len = std::fs::metadata(self.public_path(base)?).ok().filter(|m| m.is_file())?.len();
        if len == 0 {
            return None;
        }
        Some(format_size(len))
    }
}

/// FileDefaultPermissions: edit / delete with FILE_EDIT_ALL, view for anyone
pub struct FileDefaultPermissions;

impl framework::security::inherited_permissions::DefaultPermissionChecker for FileDefaultPermissions {
    fn can_view(&self, _member: Option<&framework::security::Member>) -> bool {
        true
    }
    fn can_edit(&self, member: Option<&framework::security::Member>) -> bool {
        member.is_some_and(|m| m.check(&[EDIT_ALL]))
    }
    fn can_delete(&self, member: Option<&framework::security::Member>) -> bool {
        self.can_edit(member)
    }
    fn can_create(&self, member: Option<&framework::security::Member>) -> bool {
        self.can_edit(member)
    }
}

/// File::canEdit() / canDelete() (Versioned canPublish / canUnpublish) for ChangeSetItem
pub struct FilePermissions;

impl FilePermissions {
    fn file(ds: &DataStore, obj: &framework::orm::data_object::DataObject) -> Option<File> {
        File::by_id_in(ds, Stage::Draft, obj.id()).or_else(|| File::by_id_in(ds, Stage::Live, obj.id()))
    }
}

impl versioned::permissions::ObjectPermissions for FilePermissions {
    fn can_edit(&self, ds: &DataStore, obj: &framework::orm::data_object::DataObject) -> bool {
        Self::file(ds, obj).is_some_and(|f| f.can_edit(ds))
    }
    fn can_delete(&self, ds: &DataStore, obj: &framework::orm::data_object::DataObject) -> bool {
        Self::file(ds, obj).is_some_and(|f| f.can_delete(ds))
    }
    /// File.non_live_permissions
    fn non_live_permissions(&self) -> &'static [&'static str] {
        &["CMS_ACCESS", "VIEW_DRAFT_CONTENT"]
    }
}

/// `PermissionChecker.file` (assets/_config/permissions.yml)
pub fn permission_checker() -> framework::security::inherited_permissions::InheritedPermissions<'static> {
    framework::security::inherited_permissions::InheritedPermissions::new("SilverStripe\\Assets\\File", "File", true)
        .set_default_permissions(&FileDefaultPermissions)
        .set_global_edit_permissions(&["CMS_ACCESS"])
}

/// File.app_categories (assets/_config/filetypes.yml)
pub const APP_CATEGORIES: &[(&str, &[&str])] = &[
    ("archive", &["ace", "arc", "arj", "bz", "bz2", "cab", "dmg", "gz", "hqx", "jar", "rar", "sit", "sitx", "tar", "tgz", "zip", "zipx"]),
    ("audio", &["aif", "aifc", "aiff", "apl", "au", "avr", "cda", "m4a", "mid", "midi", "mp3", "ogg", "ra", "ram", "rm", "snd", "wav", "wma"]),
    (
        "document",
        &[
            "brf", "css", "csv", "doc", "docx", "dotm", "dotx", "htm", "html", "js", "kml", "pages", "pdf", "potm", "potx", "pps", "ppt", "pptx",
            "rtf", "txt", "xhtml", "xls", "xlsx", "xltm", "xltx", "xml",
        ],
    ),
    ("image", &["alpha", "als", "bmp", "cel", "gif", "ico", "icon", "jpeg", "jpg", "pcx", "png", "ps", "psd", "tif", "tiff", "webp"]),
    ("image/supported", &["gif", "jpeg", "jpg", "png", "bmp", "ico", "webp"]),
    ("flash", &["fla", "swf"]),
    (
        "video",
        &["asf", "avi", "flv", "ifo", "m1v", "m2v", "m4v", "mkv", "mov", "mp2", "mp4", "mpa", "mpe", "mpeg", "mpg", "ogv", "qt", "vob", "webm", "wmv"],
    ),
];

/// File::get_app_category(): None is PHP false
pub fn get_app_category(ext: &str) -> Option<&'static str> {
    let ext = ext.to_lowercase();
    APP_CATEGORIES.iter().find(|(_, exts)| exts.contains(&ext.as_str())).map(|(c, _)| *c)
}

/// Versioned::get_versionnumber_by_stage() of a File (0 when not on the stage)
fn version_on(store: &DataStore, stage: Stage, id: i64) -> i64 {
    let q = Query::select()
        .column(Alias::new("Version"))
        .from(Alias::new(format!("File{}", stage.suffix())))
        .and_where(Expr::col(Alias::new("ID")).eq(id))
        .limit(1)
        .to_owned();
    store.rows(&q).first().map(|r| get_i64(r, "Version")).unwrap_or(0)
}

impl File {
    /// Whether the record is a Folder.
    pub fn is_folder(&self) -> bool {
        self.class_name == FOLDER_CLASS
    }

    /// Folder::getFilename(): the folder names up the tree and a trailing slash; File::getFilename(): FileFilename
    pub fn get_filename(&self, store: &DataStore) -> Option<String> {
        if !self.is_folder() {
            return self.filename.clone();
        }
        // File::generateFilename()
        let mut names = vec![self.name.clone().unwrap_or_default()];
        let mut parent = self.parent_id;
        for _ in 0..64 {
            if parent <= 0 {
                break;
            }
            match File::by_id_in(store, store.stage, parent) {
                Some(p) => {
                    names.push(p.name.clone().unwrap_or_default());
                    parent = p.parent_id;
                }
                None => break,
            }
        }
        names.reverse();
        Some(format!("{}/", names.join("/").trim_start_matches('/')))
    }

    /// File::exists() (Folder: isInDB())
    pub fn exists_record(&self, base: &Path) -> bool {
        if self.is_folder() {
            return self.id > 0;
        }
        self.id > 0 && self.exists(base)
    }

    /// File::getVisibility(): the asset store visibility of the tuple
    pub fn visibility(&self, base: &Path) -> Option<&'static str> {
        let (f, h) = self.tuple()?;
        AssetStore::new(base).visibility(f, h).map(|v| match v {
            Visibility::Public => "public",
            Visibility::Protected => "protected",
        })
    }

    /// File::appCategory()
    pub fn app_category(&self) -> Option<&'static str> {
        get_app_category(&self.extension())
    }

    /// File::canEdit()
    pub fn can_edit(&self, store: &DataStore) -> bool {
        let member = store.viewer.as_deref();
        if member.is_some_and(|m| m.check(&[EDIT_ALL])) {
            return true;
        }
        let checker = permission_checker();
        if self.can_edit_type.as_deref() == Some("Inherit") && self.parent_id > 0 {
            return checker.can_edit(store, self.parent_id, member);
        }
        checker.can_edit(store, self.id, member)
    }

    /// File::canDelete()
    pub fn can_delete(&self, store: &DataStore) -> bool {
        let Some(member) = store.viewer.as_deref() else { return false };
        if member.check(&[EDIT_ALL]) {
            return true;
        }
        permission_checker().can_delete(store, self.id, Some(member))
    }

    /// File::hasRestrictedAccess()
    pub fn has_restricted_access(&self, store: &DataStore) -> bool {
        let mut cur = self.clone();
        for _ in 0..64 {
            match cur.can_view_type.as_deref().unwrap_or("") {
                "LoggedInUsers" | "OnlyTheseUsers" | "OnlyTheseMembers" => return true,
                "Inherit" if cur.parent_id != 0 => match File::by_id_in(store, store.stage, cur.parent_id) {
                    Some(p) => cur = p,
                    None => return false,
                },
                _ => return false,
            }
        }
        false
    }

    /// Versioned::isOnDraft()
    pub fn is_on_draft(&self, store: &DataStore) -> bool {
        self.id > 0 && version_on(store, Stage::Draft, self.id) != 0
    }

    /// Versioned::isPublished()
    pub fn is_published(&self, store: &DataStore) -> bool {
        self.id > 0 && version_on(store, Stage::Live, self.id) != 0
    }

    /// Versioned::isOnDraftOnly()
    pub fn is_on_draft_only(&self, store: &DataStore) -> bool {
        self.is_on_draft(store) && !self.is_published(store)
    }

    /// Versioned::isModifiedOnDraft(): on draft and the stage versions differ
    pub fn is_modified_on_draft(&self, store: &DataStore) -> bool {
        self.id > 0 && self.is_on_draft(store) && version_on(store, Stage::Draft, self.id) != version_on(store, Stage::Live, self.id)
    }
}

impl File {
    /// `$file->findOwners()->count()` (RecursivePublishable::findOwners(), recursive, on the store's stage): the
    /// owners by the ownership config of this site – File `owned_by` BackLinks (and FileLink `owns` Linked):
    /// its FileLink records; FileLink `owned_by` Parent: the linking record; SiteTree `owned_by` VirtualPages (and
    /// VirtualPage `owns` CopyContentFrom): its virtual pages. FileLinkTracking's `owns` FileTracking is config
    /// of DataObject itself, which lookupReverseOwners() skips.
    pub fn find_owners_count(&self, store: &DataStore) -> i64 {
        use framework::orm::data_object::DataObject;
        const SITE_TREE: &str = "SilverStripe\\CMS\\Model\\SiteTree";
        if self.id <= 0 {
            return 0;
        }
        let ids = |sql: &str, id: i64| -> Vec<Vec<(String, framework::php_serialize::PhpValue)>> {
            store.prepared(sql, &[framework::php_serialize::PhpValue::Int(id)]).unwrap_or_default()
        };
        let suffix = store.stage.suffix();
        let mut seen: Vec<(String, i64)> = vec![];
        // the FileLinks of the file
        let mut pending: Vec<(String, i64)> = vec![];
        for row in ids("SELECT \"ID\", \"ParentClass\", \"ParentID\" FROM \"FileLink\" WHERE \"LinkedID\" = ? ORDER BY \"ID\"", self.id) {
            let link_id = row.first().map(|(_, v)| v.to_int()).unwrap_or(0);
            if !seen.iter().any(|(c, i)| c == "FileLink" && *i == link_id) {
                seen.push(("FileLink".into(), link_id));
                // FileLink owned_by Parent
                let class = row.get(1).map(|(_, v)| v.to_php_string()).unwrap_or_default();
                let parent_id = row.get(2).map(|(_, v)| v.to_int()).unwrap_or(0);
                if !class.is_empty() && parent_id > 0 {
                    if let Ok(Some(parent)) = DataObject::get_by_id(store, &class, parent_id) {
                        pending.push((parent.base_class(), parent.id()));
                    }
                }
            }
        }
        while let Some((base, id)) = pending.pop() {
            if seen.iter().any(|(c, i)| *c == base && *i == id) {
                continue;
            }
            seen.push((base.clone(), id));
            // SiteTree owned_by VirtualPages
            if base == SITE_TREE {
                let sql = format!(
                    "SELECT \"VirtualPage{suffix}\".\"ID\" FROM \"VirtualPage{suffix}\" INNER JOIN \"SiteTree{suffix}\" ON \"SiteTree{suffix}\".\"ID\" = \"VirtualPage{suffix}\".\"ID\" WHERE \"CopyContentFromID\" = ?"
                );
                for row in ids(&sql, id) {
                    pending.push((SITE_TREE.into(), row.first().map(|(_, v)| v.to_int()).unwrap_or(0)));
                }
            }
        }
        seen.len() as i64
    }

    /// The Member ID of `$file->Owner()` (OwnerID)
    pub fn owner_id(&self, store: &DataStore) -> i64 {
        let table = format!("File{}", store.stage.suffix());
        store
            .prepared(&format!("SELECT \"OwnerID\" FROM \"{table}\" WHERE \"ID\" = ?"), &[framework::php_serialize::PhpValue::Int(self.id)])
            .ok()
            .and_then(|r| r.first().and_then(|r| r.first().map(|(_, v)| v.to_int())))
            .unwrap_or(0)
    }
}

/// PHP float to string for the values format_size produces
fn php_float(f: f64) -> String {
    if f.fract() == 0.0 {
        format!("{}", f as i64)
    } else {
        format!("{f}")
    }
}

/// `File::format_size()`
pub fn format_size(size: u64) -> String {
    let s = size as f64;
    if size < 1024 {
        return format!("{size} bytes");
    }
    if size < 1024 * 1024 {
        return format!("{} KB", php_float((s / 1024.0).round()));
    }
    if size < 1024 * 1024 * 10 {
        return format!("{} MB", php_float((s / (1024.0 * 1024.0) * 10.0).round() / 10.0));
    }
    if size < 1024 * 1024 * 1024 {
        return format!("{} MB", php_float((s / (1024.0 * 1024.0)).round()));
    }
    format!("{} GB", php_float((s / (1024.0 * 1024.0 * 1024.0) * 10.0).round() / 10.0))
}

/// File::get_icon_for_extension($extension): the first of `{ext}`, `{category}`, `generic` that has an icon
/// in silverstripe/framework, as its resource URL
pub fn get_icon_for_extension(e: &framework::view::Engine, extension: &str) -> Option<String> {
    let extension = extension.to_lowercase();
    let category = get_app_category(&extension).unwrap_or("").to_string();
    for candidate in [extension.as_str(), category.as_str(), "generic"] {
        let rel = format!("client/images/app_icons/{candidate}_92.png");
        if e.base_path.join("vendor/silverstripe/framework").join(&rel).is_file() {
            return Some(e.module_resource_url(&format!("silverstripe/framework:{rel}")));
        }
    }
    None
}

impl File {
    /// Folder::getFilename(): the path of the folder (its parents' names and its own) with a trailing slash
    pub fn folder_filename(&self, store: &DataStore) -> String {
        let mut names = vec![self.name.clone().unwrap_or_default()];
        let mut parent = self.parent_id;
        for _ in 0..64 {
            if parent == 0 {
                break;
            }
            match File::by_id(store, parent) {
                Some(p) => {
                    names.push(p.name.clone().unwrap_or_default());
                    parent = p.parent_id;
                }
                None => break,
            }
        }
        names.reverse();
        format!("{}/", names.join("/"))
    }

    /// The Versioned state of the record: (isPublished(), isModifiedOnDraft(), isOnDraftOnly())
    pub fn versioned_state(&self, store: &DataStore) -> (bool, bool, bool) {
        let version = |table: &str| {
            let q = Query::select().column(Alias::new("Version")).from(Alias::new(table)).and_where(Expr::col(Alias::new("ID")).eq(self.id)).limit(1).to_owned();
            store.rows(&q).first().map(|r| get_i64(r, "Version"))
        };
        let (draft, live) = (version("File"), version("File_Live"));
        let published = live.is_some();
        // isOnDraft() && stagesDiffer()
        let modified = draft.is_some() && draft != live;
        let draft_only = draft.is_some() && !published;
        (published, modified, draft_only)
    }
}

#[cfg(test)]
mod inherited_permissions_tests {
    use super::*;
    use framework::security::Member;

    /// PermissionChecker.file on a database (IPR_DB) as PHP's scratch ip.php prints it
    #[test]
    #[ignore]
    fn file_permissions_match_php() {
        let Ok(db) = std::env::var("IPR_DB") else { return };
        let cfg = framework::orm::DbConfig { host: "127.0.0.1".into(), port: 3306, user: "root".into(), pass: "root".into(), name: db };
        let pool = framework::orm::pool(&cfg, 2);
        let ds = DataStore::new(pool.get_conn().unwrap(), std::path::PathBuf::from("."));
        let ids = [1, 2, 3, 4, 5, 6, 7, 99];
        let fmt = |a: std::collections::BTreeMap<i64, bool>| a.iter().map(|(k, v)| format!("{k}:{}", *v as u8)).collect::<Vec<_>>().join(",");
        let mut out = String::new();
        for global in [&[] as &'static [&'static str], &["CMS_ACCESS"]] {
            for mid in [0, 1, 2] {
                let p = permission_checker().set_global_edit_permissions(global);
                let m = if mid > 0 { Member::load(&ds, mid) } else { None };
                let m = m.as_ref();
                out += &format!("g={} m={mid} view={} edit={} delete={}\n", global.join("|"), fmt(p.can_view_multiple(&ds, &ids, m, true)), fmt(p.can_edit_multiple(&ds, &ids, m, true)), fmt(p.can_delete_multiple(&ds, &ids, m, true)));
                let single: Vec<String> = [0, 1, 3, 5].iter().map(|id| format!("{id}:{}{}{}", p.can_view(&ds, *id, m) as u8, p.can_edit(&ds, *id, m) as u8, p.can_delete(&ds, *id, m) as u8)).collect();
                out += &format!("  single {}\n", single.join(" "));
            }
        }
        print!("{out}");
        if let Ok(f) = std::env::var("IPR_OUT") {
            std::fs::write(f, out).unwrap();
        }
    }
}
