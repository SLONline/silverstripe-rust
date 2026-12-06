//! `SilverStripe\Reports\SiteWideContentReport\Reports\SitewideContentReport` (reports/code/SiteWideContentReport/Reports/SitewideContentReport.php)
//! – the draft pages and the files, each in a GridFieldBasicContentReport. The pages come from
//! the CMS (registered with [`set_page_source`]), as SiteTree lives in silverstripe/cms.

use crate::site_wide_content_report::extensions::sitewide_content_taxonomy::SitewideContentTaxonomy;
use crate::site_wide_content_report::form::grid_field_basic_content_report::GridFieldBasicContentReport;
use std::any::Any;
use std::rc::Rc;
use std::sync::RwLock;

use admin::admin_controller::AdminRequest;
use admin::left_and_main::LeftAndMain;
use framework::control::parse_query;
use framework::forms::grid_field::grid_field::{GridField, GridFieldComponent, GridModel, GridRecord};
use framework::forms::grid_field::grid_field_data_columns::{ColumnCallback, Formatter, GridFieldDataColumns};
use framework::forms::grid_field::{
    grid_field_button_row::GridFieldButtonRow, grid_field_export_button::GridFieldExportButton, grid_field_paginator::GridFieldPaginator,
    grid_field_print_button::GridFieldPrintButton, grid_field_sortable_header::GridFieldSortableHeader,
    grid_field_toolbar_header::GridFieldToolbarHeader,
};
use framework::forms::FormField;
use framework::php_serialize::PhpValue;
use framework::view::dbfield::parse_date;
use framework::view::render::Renderer;
use framework::view::value::{raw2xml, Value};

use crate::report::{count, status_flag_markup, ReportClass};

/// The PHP class name of SitewideContentReport.
pub const CLASS_NAME: &str = "SilverStripe\\Reports\\SiteWideContentReport\\Reports\\SitewideContentReport";
const FOLDER: &str = "SilverStripe\\Assets\\Folder";

/// The report class definition.
pub static CLASS: ReportClass = ReportClass {
    class: CLASS_NAME,
    title,
    description,
    count: get_count,
    can_view: None,
    cms_fields_override: Some(cms_fields),
    grid_field_named: Some(grid_field_named),
    ..ReportClass::BASE
};

/// A record of the report: its fields, Versioned status flags
pub struct ContentRecord {
    /// The record ID.
    pub id: i64,
    /// The record class.
    pub class_name: String,
    /// The fields of the record (the report columns).
    pub fields: Vec<(String, Value)>,
    /// The status flags (CSS class, text, title) shown as badges.
    pub flags: Vec<(&'static str, String, String)>,
}

impl GridRecord for ContentRecord {
    fn id(&self) -> i64 {
        self.id
    }

    fn class_name(&self) -> String {
        self.class_name.clone()
    }

    fn field(&self, name: &str) -> Value {
        self.fields.iter().find(|(k, _)| k == name).map(|(_, v)| v.clone()).unwrap_or(Value::Null)
    }

    fn status_flag_markup(&self, css_class: &str) -> String {
        status_flag_markup(&self.flags, css_class)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// `Versioned::get_by_stage(SiteTree::class, 'Stage')`: records with Title, Created,
/// LastEdited, i18n_singular_name, RelativeLink, AbsoluteLink, MetaDescription and the
/// IsPage / IsPublished / IsModifiedOnDraft booleans
pub type PageSource = fn(&AdminRequest, &Renderer) -> Vec<Rc<dyn GridRecord>>;

static PAGE_SOURCE: RwLock<Option<PageSource>> = RwLock::new(None);

/// Registered by silverstripe/cms
pub fn set_page_source(f: PageSource) {
    *PAGE_SOURCE.write().unwrap() = Some(f);
}

/// The SiteTree columns a DataList sorts by
const PAGE_SORTABLE: &[&str] = &["ID", "ClassName", "LastEdited", "Created", "Title", "MenuTitle", "URLSegment", "Content", "Sort", "ParentID"];
/// The File columns a DataList sorts by
const FILE_SORTABLE: &[&str] = &["ID", "ClassName", "LastEdited", "Created", "Name", "Title", "ParentID"];

fn title(r: &Renderer) -> String {
    r.engine.translate(&format!("{CLASS_NAME}.Title"), "Site-wide content report")
}

fn description(_st: &AdminRequest, r: &Renderer) -> String {
    r.engine.translate(&format!("{CLASS_NAME}.Description"), "All pages and files across the system")
}

/// getCount(): draft pages + files
fn get_count(st: &AdminRequest) -> i64 {
    count(st, "SELECT COUNT(*) FROM `SiteTree`", &[]) + count(st, "SELECT COUNT(*) FROM `File`", &[])
}

/// `File::get()` (default sort Name)
fn files(st: &AdminRequest, r: &Renderer) -> Vec<Rc<dyn GridRecord>> {
    let rows = st
        .store
        .prepared(
            "SELECT `File`.`ID`, `File`.`ClassName`, `File`.`Name`, `File`.`Title`, `File`.`FileFilename`, `File`.`FileHash`, `File`.`ParentID`, \
             `File`.`Created`, `File`.`LastEdited`, `File`.`Version`, `File_Live`.`Version` AS `LiveVersion` \
             FROM `File` LEFT JOIN `File_Live` ON `File_Live`.`ID` = `File`.`ID` ORDER BY `File`.`Name` ASC",
            &[],
        )
        .unwrap_or_default();
    struct Row {
        id: i64,
        class: String,
        name: String,
        parent: i64,
    }
    let all: Vec<(Row, Vec<(String, PhpValue)>)> = rows
        .into_iter()
        .map(|row| {
            let get = |k: &str| row.iter().find(|(c, _)| c == k).map(|(_, v)| v.clone()).unwrap_or(PhpValue::Null);
            let int = |k: &str| get(k).as_int().or_else(|| get(k).as_str().and_then(|s| s.parse().ok())).unwrap_or(0);
            (Row { id: int("ID"), class: get("ClassName").as_str().unwrap_or("").to_string(), name: get("Name").as_str().unwrap_or("").to_string(), parent: int("ParentID") }, row)
        })
        .collect();
    // Folder::getFilename(): the parents' names
    let folder_path = |mut id: i64| {
        let mut parts = vec![];
        for _ in 0..64 {
            let Some((f, _)) = all.iter().find(|(f, _)| f.id == id) else { break };
            parts.push(f.name.clone());
            id = f.parent;
            if id == 0 {
                break;
            }
        }
        parts.reverse();
        format!("{}/", parts.join("/"))
    };
    let base = &st.store.base_path;
    all.iter()
        .map(|(f, row)| {
            let get = |k: &str| row.iter().find(|(c, _)| c == k).map(|(_, v)| v.clone()).unwrap_or(PhpValue::Null);
            let date = |k: &str| get(k).as_str().and_then(parse_date).map(Value::Datetime).unwrap_or(Value::Null);
            let is_folder = f.class == FOLDER;
            let filename = if is_folder { folder_path(f.id) } else { get("FileFilename").as_str().unwrap_or("").to_string() };
            let file = assets::File {
                id: f.id,
                class_name: f.class.clone(),
                name: Some(f.name.clone()),
                title: get("Title").as_str().map(str::to_string),
                filename: get("FileFilename").as_str().map(str::to_string),
                hash: get("FileHash").as_str().map(str::to_string),
                parent_id: f.parent,
                can_view_type: None,
                version: 0,
                ..Default::default()
            };
            let file_type = if is_folder {
                r.engine.translate(&format!("{FOLDER}.SINGULARNAME"), "Folder")
            } else {
                file_type(&filename, r)
            };
            let size = if is_folder { None } else { file.size(base) };
            // File::getAbsoluteURL()
            let absolute = if is_folder { None } else { file.url_for(&st.store, false).map(|u| framework::control::absolute_url(&st.req.absolute_base_url(), &u)) };
            Rc::new(ContentRecord {
                id: f.id,
                class_name: f.class.clone(),
                fields: vec![
                    ("Title".into(), get("Title").as_str().map(Value::varchar).unwrap_or(Value::Null)),
                    ("Created".into(), date("Created")),
                    ("LastEdited".into(), date("LastEdited")),
                    ("FileType".into(), Value::text(file_type)),
                    ("Size".into(), size.map(Value::text).unwrap_or(Value::Bool(false))),
                    ("Filename".into(), Value::text(filename)),
                    ("AbsoluteLink".into(), absolute.map(Value::text).unwrap_or(Value::Null)),
                    ("IsPage".into(), Value::Bool(false)),
                ],
                flags: status_flags(get("Version").to_int(), get("LiveVersion"), r),
            }) as Rc<dyn GridRecord>
        })
        .collect()
}

/// Versioned::updateStatusFlags() of a draft File (VersionedGridFieldStateExtension shows them as badges)
fn status_flags(version: i64, live_version: PhpValue, r: &Renderer) -> Vec<(&'static str, String, String)> {
    const V: &str = "SilverStripe\\Versioned\\Versioned";
    let e = r.engine;
    if matches!(live_version, PhpValue::Null) {
        // isOnDraftOnly()
        vec![(
            "addedtodraft",
            e.translate(&format!("{V}.FLAG_ADDEDTODRAFT_SHORT"), "Draft"),
            e.translate(&format!("{V}.FLAG_ADDEDTODRAFT_HELP"), "Item has not been published yet"),
        )]
    } else if live_version.to_int() != version {
        // isModifiedOnDraft()
        vec![(
            "modified",
            e.translate(&format!("{V}.FLAG_MODIFIEDONDRAFT_SHORT"), "Modified"),
            e.translate(&format!("{V}.FLAG_MODIFIEDONDRAFT_HELP"), "Item has unpublished changes"),
        )]
    } else {
        vec![]
    }
}

/// File.file_types (assets/_config/filetypes.yml)
const FILE_TYPES: &[(&str, &str)] = &[
    ("gif", "GIF image - good for diagrams"),
    ("jpg", "JPEG image - good for photos"),
    ("jpeg", "JPEG image - good for photos"),
    ("png", "PNG image - good general-purpose format"),
    ("ico", "Icon image"),
    ("tiff", "Tagged image format"),
    ("doc", "Word document"),
    ("xls", "Excel spreadsheet"),
    ("ppt", "PowerPoint presentation"),
    ("docx", "Word document"),
    ("xlsx", "Excel spreadsheet"),
    ("pptx", "PowerPoint presentation"),
    ("zip", "ZIP compressed file"),
    ("gz", "GZIP compressed file"),
    ("dmg", "Apple disk image"),
    ("pdf", "Adobe Acrobat PDF file"),
    ("mp3", "MP3 audio file"),
    ("wav", "WAV audio file"),
    ("avi", "AVI video file"),
    ("mpg", "MPEG video file"),
    ("mpeg", "MPEG video file"),
    ("js", "Javascript file"),
    ("css", "CSS file"),
    ("html", "HTML file"),
    ("htm", "HTML file"),
    ("webp", "WEBP Image"),
    ("brf", "Braille ASCII file"),
];

/// File::get_file_type()
fn file_type(filename: &str, r: &Renderer) -> String {
    let base = filename.rsplit('/').next().unwrap_or("");
    let ext = base.rfind('.').map(|i| base[i + 1..].to_lowercase()).unwrap_or_default();
    match FILE_TYPES.iter().find(|(e, _)| *e == ext) {
        Some((_, d)) => {
            let mut c = ext.chars();
            let ucfirst = c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default();
            r.engine.translate(&format!("SilverStripe\\Assets\\File.{ucfirst}Type"), d)
        }
        None => "unknown".into(),
    }
}

/// A columns() entry: source, title, formatting, datasource, print only
pub(crate) struct Column {
    pub(crate) source: &'static str,
    pub(crate) title: String,
    pub(crate) formatting: Option<Formatter>,
    pub(crate) datasource: Option<ColumnCallback>,
    pub(crate) print_only: bool,
}

pub(crate) fn col(source: &'static str, title: String) -> Column {
    Column { source, title, formatting: None, datasource: None, print_only: false }
}

/// columns($itemType)
fn columns(item_type: &str, r: &Renderer) -> Vec<Column> {
    let t = |k: &str, d: &str| r.engine.translate(&format!("{CLASS_NAME}.{k}"), d);
    let nice = |field: &'static str| -> Formatter {
        Rc::new(move |_value, item, r| item.field(field).call("nice", &[], r).map(|v| v.raw(r)).unwrap_or_default())
    };
    // `'link' => true`
    let link: Formatter = Rc::new(|value, item, r| {
        if item.field("IsPage").truthy() {
            format!("<a href='admin/pages/edit/show/{}'>{value}</a>", item.id())
        } else {
            let _ = r;
            format!("<a href=\"admin/assets/EditForm/field/File/item/{}/edit\" target=\"_blank\" rel=\"noopener\">{value}</a>", item.id())
        }
    });
    let mut cols = vec![
        Column { formatting: Some(link), ..col("Title", t("Name", "Name")) },
        Column { formatting: Some(nice("Created")), ..col("Created", t("Created", "Date created")) },
        Column { formatting: Some(nice("LastEdited")), ..col("LastEdited", t("LastEdited", "Date last edited")) },
    ];
    if item_type == "Pages" {
        let (draft, changes, published) = (t("Draft", "Draft"), t("PublishedWithChanges", "Published (with changes)"), t("Published", "Published"));
        let stage: Formatter = Rc::new(move |_value, item, _r| {
            if !item.field("IsPublished").truthy() {
                draft.clone()
            } else if item.field("IsModifiedOnDraft").truthy() {
                changes.clone()
            } else {
                published.clone()
            }
        });
        cols.push(col("i18n_singular_name", t("PageType", "Page type")));
        cols.push(Column { formatting: Some(stage), ..col("StageState", t("Stage", "Stage")) });
        cols.push(col("RelativeLink", t("Link", "Link")));
        cols.push(Column { print_only: true, ..col("MetaDescription", t("MetaDescription", "Description")) });
    } else {
        let ds: ColumnCallback = Rc::new(|item, _c, _r| item.field("FileType"));
        cols.push(Column { datasource: Some(ds), ..col("FileType", t("FileType", "File type")) });
        cols.push(col("Size", t("Size", "Size")));
        cols.push(col("Filename", t("Directory", "Directory")));
    }
    // $this->extend('updateColumns', $itemType, $columns)
    SitewideContentTaxonomy::update_columns(item_type, &mut cols, r);
    cols
}

/// getReportField($itemType)
fn report_field(lam: &Rc<LeftAndMain>, form_action: &str, item_type: &str, r: &Renderer) -> Rc<GridField> {
    let st = &lam.st;
    let items = if item_type == "Pages" {
        match *PAGE_SOURCE.read().unwrap() {
            Some(f) => f(st, r),
            None => vec![],
        }
    } else {
        files(st, r)
    };
    let mut data_columns = GridFieldDataColumns::default();
    let mut display = vec![];
    let mut export = vec![];
    for c in columns(item_type, r) {
        if let Some(f) = c.formatting {
            data_columns.field_formatting.push((c.source.into(), f));
        }
        // addDataFields()
        if let Some(d) = c.datasource {
            data_columns.callbacks.push((c.source.into(), d));
        }
        if !c.print_only {
            display.push((c.source.to_string(), c.title.clone()));
        }
        export.push((c.source.to_string(), c.title));
    }
    data_columns.display_fields = display;
    // getPrintExportColumns(): AbsoluteLink instead of RelativeLink
    export.retain(|(s, _)| s != "RelativeLink");
    export.push(("AbsoluteLink".into(), r.engine.translate(&format!("{CLASS_NAME}.Link"), "Link")));
    let mut print = GridFieldPrintButton::new("buttons-after-left");
    print.print_columns = export.clone();
    let mut export_button = GridFieldExportButton::new("buttons-after-left");
    export_button.export_columns = export;
    let components: Vec<Rc<dyn GridFieldComponent>> = vec![
        Rc::new(GridFieldToolbarHeader),
        Rc::new(GridFieldSortableHeader::default()),
        Rc::new(data_columns),
        Rc::new(GridFieldPaginator::new(None)),
        Rc::new(GridFieldButtonRow::new("after")),
        Rc::new(print),
        Rc::new(export_button),
    ];
    let sortable = if item_type == "Pages" { PAGE_SORTABLE } else { FILE_SORTABLE };
    // the list's dataClass(): SiteTree / File
    let plural = if item_type == "Pages" {
        r.engine.translate("SilverStripe\\CMS\\Model\\SiteTree.PLURALNAME", "Pages")
    } else {
        r.engine.translate("SilverStripe\\Assets\\File.PLURALNAME", "Files")
    };
    let model = GridModel { class: CLASS_NAME.into(), plural_name: plural, sortable: sortable.iter().map(|s| s.to_string()).collect(), ..GridModel::default() };
    let mut gf = GridField::new(&format!("Report-{item_type}"), "Form_EditForm", form_action, model, items, components);
    GridFieldBasicContentReport::apply(&mut gf);
    gf.request_vars = parse_query(st.req.query.as_deref().unwrap_or(""));
    gf.sudo_mode_active = st.sudo_mode_active;
    Rc::new(gf)
}

fn grid_field_named(lam: &Rc<LeftAndMain>, form_action: &str, name: &str, r: &Renderer) -> Option<Rc<GridField>> {
    match name {
        "Report-Pages" => Some(report_field(lam, form_action, "Pages", r)),
        "Report-Files" => Some(report_field(lam, form_action, "Files", r)),
        _ => None,
    }
}

fn holder(lam: &Rc<LeftAndMain>, gf: Rc<GridField>, r: &Renderer) -> FormField {
    let html = gf.field_holder(r);
    lam.session_writes.borrow_mut().extend(gf.session_writes.borrow_mut().drain(..));
    FormField::literal(&gf.name, &html)
}

/// getCMSFields(): the report's fields with the Pages field, then a "Files" header and the
/// Files field
fn cms_fields(report: &'static ReportClass, lam: &Rc<LeftAndMain>, form_action: &str, r: &Renderer) -> Vec<FormField> {
    r.requirements.borrow_mut().css("silverstripe/reports: client/dist/styles/sitewidecontentreport.css", None);
    let mut fields = vec![];
    let description = (report.description)(&lam.st, r);
    if !description.is_empty() {
        fields.push(FormField::literal("ReportDescription", &format!("<p>{description}</p>")));
    }
    fields.push(holder(lam, report_field(lam, form_action, "Pages", r), r));
    let files_title = r.engine.translate(&format!("{CLASS_NAME}.Files"), "Files");
    fields.push(FormField::literal("FilesTitle", &format!("<h3 id=\"Form_EditForm_FilesTitle\">{}</h3>", raw2xml(&files_title))));
    fields.push(holder(lam, report_field(lam, form_action, "Files", r), r));
    fields
}
