//! `SilverStripe\ErrorPage\ErrorPage` (errorpage/src/ErrorPage.php): the ErrorPage records, response_for(), the default
//! 404/500 pages (requireDefaultRecords()), the static error files `assets/error-<code>.html`
//! (writeStaticPage() on publish, get_content_for_errorcode()) and the CMS fields.
//!
//! Config as in the project (no overrides): dev_append_error_message true, enable_static_file true, store_filepath
//! null, allowed_error_codes null; no extensions (updateDefaultRecords, updateErrorFilename, on…StaticWrite).

use std::path::Path;
use std::rc::Rc;

use cms::extensions::ErrorBody;
use cms::model::{SiteTree, SiteTreeStore};
use framework::orm::data_list::DataList;
use framework::orm::data_object::{DataObject, DataObjectHooks, OrmError};
use framework::orm::data_object_schema::{ClassSpec, Lit};
use framework::orm::{DataStore, Stage};
use framework::php_serialize::{Key, PhpValue};
use framework::view::i18n::Translator;
use sea_query::{Alias, Expr, ExprTrait};

/// The PHP class name of ErrorPage.
pub const CLASS: &str = "SilverStripe\\ErrorPage\\ErrorPage";

/// ErrorPage.dev_append_error_message
const DEV_APPEND_ERROR_MESSAGE: bool = true;
/// ErrorPage.enable_static_file
const ENABLE_STATIC_FILE: bool = true;
/// ErrorPage.store_filepath
const STORE_FILEPATH: Option<&str> = None;
/// ErrorPage.allowed_error_codes (null: all codes of getCodes())
const ALLOWED_ERROR_CODES: Option<&[i64]> = None;
/// SiteTree.create_default_pages
const CREATE_DEFAULT_PAGES: bool = true;

/// Whether the page is an ErrorPage (by its ClassName).
pub fn is_error_page(page: &SiteTree) -> bool {
    page.class_name == CLASS
}

/// Lookup of ErrorPage records in a data store.
pub trait ErrorPageStore {
    /// `ErrorPage::get()->filter('ErrorCode', $code)->first()`
    fn error_page(&self, code: i64) -> Option<Rc<SiteTree>>;
}

impl ErrorPageStore for DataStore {
    fn error_page(&self, code: i64) -> Option<Rc<SiteTree>> {
        self.page_where(Expr::col((Alias::new(format!("ErrorPage{}", self.stage.suffix())), Alias::new("ErrorCode"))).eq(code))
    }
}

/// ErrorPage DataObject config (the write side)
pub static SPEC: ClassSpec = ClassSpec {
    class: CLASS,
    parent: "Page",
    table_name: Some("ErrorPage"),
    db: &[("ErrorCode", "Int")],
    has_one: &[],
    has_many: &[],
    defaults: &[("ShowInMenus", Lit::Int(0)), ("ShowInSearch", Lit::Int(0)), ("ErrorCode", Lit::Int(400))],
    extensions: &[],
    cascade_deletes: &[],
    many_many: &[],
    belongs_many_many: &[],
    many_many_through: &[],
};

/// `SilverStripe\ErrorPage\ErrorPage`: the class-level methods and the ORM hooks of ErrorPage.
pub struct ErrorPage;

/// The ErrorPage ORM hooks (`DataObjectHooks`).
pub static HOOKS: ErrorPage = ErrorPage;

impl ErrorPage {
    /// canAddChildren(): never
    pub fn can_add_children() -> bool {
        false
    }

    /// response_for($statusCode, $errorMessage): the ErrorPage record for the code rendered through the standard
    /// request method, else the static file written on publish, else None. The record keeps the developer message
    /// appended to its Content on dev environments. Rust difference: `$ResponseErrorMessage` (the message as a
    /// template variable on test/live) is not exposed to the templates.
    pub fn response_for(store: &DataStore, status_code: u16, error_message: Option<&str>, is_dev: bool) -> Option<ErrorBody> {
        // first attempt to dynamically generate the error page
        if let Some(error_page) = store.error_page(status_code as i64) {
            let mut error_page = error_page;
            if let Some(msg) = error_message.filter(|m| !m.is_empty()) {
                // Dev environments will have the error message added regardless of template changes
                if is_dev && DEV_APPEND_ERROR_MESSAGE {
                    let mut p = (*error_page).clone();
                    let content = p.content.take().unwrap_or_default();
                    p.content = Some(format!("{content}\n<p><b>Error detail: {}</b></p>", framework::view::dbfield::raw2xml(msg)));
                    error_page = Rc::new(p);
                }
            }
            return Some(ErrorBody::Page(error_page));
        }
        // then fall back on a cached version
        Self::get_content_for_errorcode(&store.base_path, status_code).map(ErrorBody::Static)
    }

    /// requireDefaultRecords(): a published 404 and 500 page with their static files (SiteTree.create_default_pages);
    /// the DB::alteration_message() lines
    pub fn require_default_records(store: &DataStore, i18n: &Translator) -> Result<Vec<(String, &'static str)>, OrmError> {
        let mut messages = vec![];
        if !CREATE_DEFAULT_PAGES {
            return Ok(messages);
        }
        for default_data in Self::get_default_records(i18n) {
            Self::require_default_record_fixture(store, default_data, &mut messages)?;
        }
        Ok(messages)
    }

    /// requireDefaultRecordFixture(): build the default record from its specification
    fn require_default_record_fixture(store: &DataStore, default_data: Vec<(&'static str, PhpValue)>, messages: &mut Vec<(String, &'static str)>) -> Result<(), OrmError> {
        let code = default_data.iter().find(|(k, _)| *k == "ErrorCode").map(|(_, v)| v.to_int()).unwrap_or(0);
        let mut page = match DataList::create(CLASS).filter("ErrorCode", PhpValue::Int(code)).first(store)? {
            Some(p) => p,
            None => {
                let mut p = DataObject::create(store, CLASS);
                for (k, v) in default_data {
                    p.set(store, k, v);
                }
                p.write(store)?;
                p
            }
        };
        // Ensure page is published at latest version
        if !Self::is_live_version(store, &page)? {
            Self::publish_single(store, &mut page)?;
        }
        // Check if static files are enabled
        if !ENABLE_STATIC_FILE {
            return Ok(());
        }
        // Force create or refresh of static page
        let static_exists = Self::has_static_page(store, &page);
        let success = Self::write_static_page(store, &page);
        messages.push(if !success {
            (format!("{code} error page could not be created. Please check permissions"), "error")
        } else if static_exists {
            (format!("{code} error page refreshed"), "created")
        } else {
            (format!("{code} error page created"), "created")
        });
        Ok(())
    }

    /// Versioned::isLiveVersion(): the record's Version is the live version
    fn is_live_version(store: &DataStore, page: &DataObject) -> Result<bool, OrmError> {
        let id = match page.id() {
            0 => page.get_field("OldID").to_int(),
            id => id,
        };
        if id == 0 || !versioned::versioned::is_published(store, page)? {
            return Ok(false);
        }
        let live = versioned::versioned::get_versionnumber_by_stage(store, cms::model::site_tree::CLASS, Stage::Live, id)?;
        Ok(PhpValue::Int(live.unwrap_or(0)).loose_eq(&page.get_field("Version")))
    }

    /// getDefaultRecords(): the 404 and 500 pages
    fn get_default_records(i18n: &Translator) -> Vec<Vec<(&'static str, PhpValue)>> {
        let t = |key: &str, default: &str| PhpValue::Str(i18n.t(&format!("{CLASS}.{key}"), default, &[]));
        vec![
            vec![
                ("ErrorCode", PhpValue::Int(404)),
                ("Title", t("DEFAULTERRORPAGETITLE", "Page not found")),
                (
                    "Content",
                    t(
                        "DEFAULTERRORPAGECONTENT",
                        "<p>Sorry, it seems you were trying to access a page that doesn't exist.</p><p>Please check the spelling of the URL you were trying to access and try again.</p>",
                    ),
                ),
            ],
            vec![
                ("ErrorCode", PhpValue::Int(500)),
                ("Title", t("DEFAULTSERVERERRORPAGETITLE", "Server error")),
                ("Content", t("DEFAULTSERVERERRORPAGECONTENT", "<p>Sorry, there was a problem with handling your request.</p>")),
            ],
        ]
    }

    /// getCMSFields(): the ErrorCode dropdown before the Content (beforeUpdateCMSFields)
    pub fn get_cms_fields(_record: &cms::model::site_tree_cms_fields::SiteTreeRecord, fields: &framework::forms::field_list::FieldList, e: &framework::view::Engine) {
        use framework::forms::dropdown_field::DropdownField;
        use framework::forms::form_field::rc;
        let field = DropdownField::new("ErrorCode", Some(PhpValue::Str(Self::field_label(e, "ErrorCode"))), Self::get_codes(e), PhpValue::Null);
        let _ = fields.add_field_to_tab("Root.Main", rc(field), Some("Content"));
    }

    /// publishSingle(): parent::publishSingle(), then writeStaticPage()
    pub fn publish_single(store: &DataStore, page: &mut DataObject) -> Result<bool, OrmError> {
        // the onAfterPublish hook of HOOKS writes the static page
        versioned::versioned::publish_single(store, page)
    }

    /// The static file of the store (GeneratedAssetHandler in the public assets, store_filepath)
    fn store_path(filename: &str) -> String {
        // File::join_paths(store_filepath, $filename)
        match STORE_FILEPATH {
            Some(dir) if !dir.is_empty() => format!("{}/{filename}", dir.trim_matches('/')),
            _ => filename.to_string(),
        }
    }

    /// hasStaticPage(): static content is cached for this page
    fn has_static_page(store: &DataStore, page: &DataObject) -> bool {
        if !ENABLE_STATIC_FILE {
            return false;
        }
        let path = Self::store_path(&Self::get_error_filename(page.get_field("ErrorCode").to_int()));
        Self::get_asset_handler(&store.base_path).get_content(&path, None).is_some_and(|c| !c.is_empty())
    }

    /// SiteTree::getAbsoluteLiveLink() made relative (Director::makeRelative()): the live record's link with
    /// `?stage=Live`
    fn live_link(ds: &DataStore, obj: &DataObject) -> Option<String> {
        let live = |id: i64| versioned::versioned::get_by_stage(cms::model::site_tree::CLASS, Stage::Live).by_id(ds, id).ok().flatten();
        let rec = live(obj.id())?;
        // SiteTree::RelativeLink() over the live parents
        let mut segments = vec![rec.get_str("URLSegment")];
        let mut parent = rec.get_field("ParentID").to_int();
        let mut seen = vec![rec.id()];
        while parent > 0 && !seen.contains(&parent) {
            seen.push(parent);
            let Some(p) = live(parent) else { break };
            segments.insert(0, p.get_str("URLSegment"));
            parent = p.get_field("ParentID").to_int();
        }
        let rel = if segments.len() == 1 && segments[0] == cms::model::HOMEPAGE_LINK { String::new() } else { segments.join("/") };
        Some(framework::control::join_links(&[&rel, "?stage=Live"]))
    }

    /// writeStaticPage(): render the published page as a non-member in live mode (Director::test()) and store it as
    /// the static error file
    pub fn write_static_page(ds: &DataStore, obj: &DataObject) -> bool {
        if !ENABLE_STATIC_FILE {
            return false;
        }
        let Some(url) = Self::live_link(ds, obj) else { return false };
        let host = ds.host.clone().unwrap_or_else(framework::control::director::cli_host);
        let Some(res) = framework::control::director::test(&host, &url) else { return false };
        // Make sure we have content to save
        if res.body.is_empty() {
            return false;
        }
        let path = Self::store_path(&Self::get_error_filename(obj.get_field("ErrorCode").to_int()));
        Self::get_asset_handler(&ds.base_path).set_content(&path, &res.body);
        true
    }

    /// fieldLabels(): parent labels with ErrorCode from ErrorPage.CODE
    pub fn field_label(e: &framework::view::Engine, name: &str) -> String {
        match name {
            "ErrorCode" => e.translate(&format!("{CLASS}.CODE"), "Error code"),
            other => other.to_string(),
        }
    }

    /// get_content_for_errorcode(): the statically cached content for an error code (GeneratedAssetHandler::getContent())
    pub fn get_content_for_errorcode(base: &Path, status_code: u16) -> Option<String> {
        if !ENABLE_STATIC_FILE {
            return None;
        }
        let s = Self::get_asset_handler(base).get_content(&Self::store_path(&Self::get_error_filename(status_code as i64)), None)?;
        (!s.is_empty()).then_some(s)
    }

    /// get_error_filename(): the filename identifier for an error code
    pub fn get_error_filename(status_code: i64) -> String {
        format!("error-{status_code}.html")
    }

    /// get_asset_handler(): GeneratedAssetHandler – the public assets directory
    fn get_asset_handler(base: &Path) -> assets::flysystem::generated_assets::GeneratedAssets {
        assets::flysystem::generated_assets::GeneratedAssets::new(base)
    }

    /// getCodes(): the error codes allowed in the CMS
    fn get_codes(e: &framework::view::Engine) -> PhpValue {
        const CODES: &[(i64, &str)] = &[
            (400, "400 - Bad Request"),
            (401, "401 - Unauthorized"),
            (402, "402 - Payment Required"),
            (403, "403 - Forbidden"),
            (404, "404 - Not Found"),
            (405, "405 - Method Not Allowed"),
            (406, "406 - Not Acceptable"),
            (407, "407 - Proxy Authentication Required"),
            (408, "408 - Request Timeout"),
            (409, "409 - Conflict"),
            (410, "410 - Gone"),
            (411, "411 - Length Required"),
            (412, "412 - Precondition Failed"),
            (413, "413 - Request Entity Too Large"),
            (414, "414 - Request-URI Too Long"),
            (415, "415 - Unsupported Media Type"),
            (416, "416 - Request Range Not Satisfiable"),
            (417, "417 - Expectation Failed"),
            (418, "418 - I'm a teapot"),
            (421, "421 - Misdirected Request"),
            (422, "422 - Unprocessable Entity"),
            (423, "423 - Locked"),
            (424, "424 - Failed Dependency"),
            (425, "425 - Too Early"),
            (426, "426 - Upgrade Required"),
            (428, "428 - Precondition Required"),
            (429, "429 - Too Many Requests"),
            (431, "431 - Request Header Fields Too Large"),
            (451, "451 - Unavailable For Legal Reasons"),
            (500, "500 - Internal Server Error"),
            (501, "501 - Not Implemented"),
            (502, "502 - Bad Gateway"),
            (503, "503 - Service Unavailable"),
            (504, "504 - Gateway Timeout"),
            (505, "505 - HTTP Version Not Supported"),
            (506, "506 - Variant Also Negotiates"),
            (507, "507 - Insufficient Storage"),
            (508, "508 - Loop Detected"),
            (510, "510 - Not Extended"),
            (511, "511 - Network Authentication Required"),
        ];
        PhpValue::Array(
            CODES
                .iter()
                .filter(|(code, _)| ALLOWED_ERROR_CODES.is_none_or(|a| a.contains(code)))
                .map(|(code, default)| (Key::Int(*code), PhpValue::Str(e.translate(&format!("{CLASS}.CODE_{code}"), default))))
                .collect(),
        )
    }
}

impl DataObjectHooks for ErrorPage {
    /// ErrorPage::requireDefaultRecords() (dev/build): only on ErrorPage itself, the messages through
    /// DB::alteration_message()
    fn require_default_records(&self, ds: &DataStore, class: &str) -> Result<(), OrmError> {
        if class != CLASS {
            return Ok(());
        }
        let i18n = Translator::load("en_US", &framework::view::i18n::lang_dirs(&ds.base_path, &["themes/startup-theme"]));
        for (message, ty) in Self::require_default_records(ds, &i18n)? {
            framework::orm::db::DB::alteration_message(&message, ty);
        }
        Ok(())
    }

    /// publishSingle(): parent::publishSingle(), then writeStaticPage()
    fn on_hook(&self, ds: &DataStore, obj: &mut DataObject, hook: &str) -> Result<(), OrmError> {
        if hook == "onAfterPublish" {
            Self::write_static_page(ds, obj);
        }
        Ok(())
    }
}
