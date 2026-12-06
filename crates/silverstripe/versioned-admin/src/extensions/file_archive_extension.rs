//! `SilverStripe\VersionedAdmin\Extensions\FileArchiveExtension` – the ArchiveViewProvider of File: the "Files"
//! list of ArchiveAdmin (archived files the member can view), enabled only when archived files are kept
//! (`keep_archived_assets`, assets::asset_control_extension::keep_archived_assets()).
//!
//! The list is `Versioned::getRemovedFromDraft(File::class)->sort('LastEdited DESC')` filtered by canView()
//! (an ArrayList, so every column is sortable). The relations of a record read in the `removed_from_draft` mode
//! keep that mode: `Parent.Name` is the name of a parent folder that is itself removed from draft (empty for a
//! folder still in draft).

use std::collections::HashMap;
use std::rc::Rc;

use admin::left_and_main::LeftAndMain;
use admin::model_admin;
use framework::forms::grid_field::grid_field::{ArrayRecord, GridField, GridModel, GridRecord};
use framework::forms::grid_field::grid_field_data_columns::{Formatter, GridFieldDataColumns};
use framework::forms::grid_field::grid_field::GridFieldComponent;
use framework::php_serialize::PhpValue;
use framework::view::dbfield::parse_date;
use framework::view::render::Renderer;
use framework::view::value::{raw2xml, Value};

use crate::archive_admin::{archive_config, removed_from_draft_flag, ArchivedRecord, ARCHIVE_ADMIN};
use crate::forms::grid_field::grid_field_file_restore_action::{GridFieldFileRestoreAction, FILE_EXISTS_FIELD};

/// The PHP class name of the extension.
pub const CLASS: &str = "SilverStripe\\VersionedAdmin\\Extensions\\FileArchiveExtension";
const FILE: &str = "SilverStripe\\Assets\\File";

/// getArchiveFieldClass()
pub fn get_archive_field_class() -> &'static str {
    FILE
}

/// isArchiveFieldEnabled(): AssetControlExtension.keep_archived_assets || File.keep_archived_assets
pub fn is_archive_field_enabled() -> bool {
    assets::asset_control_extension::keep_archived_assets()
}

/// getArchiveField(): the "Files" GridField (createArchiveGridField() with GridFieldFileRestoreAction in place of
/// GridFieldRestoreAction)
pub fn get_archive_field(lam: &Rc<LeftAndMain>, action: &str, r: &Renderer) -> Option<GridField> {
    let e = r.engine;
    let mut columns = GridFieldDataColumns::default();
    columns.display_fields = vec![
        ("Name".into(), e.translate(&format!("{FILE}.db_Name"), "Name")),
        ("appCategory".into(), e.translate(&format!("{ARCHIVE_ADMIN}.COLUMN_TYPE"), "Type")),
        ("LastEdited".into(), e.translate(&format!("{ARCHIVE_ADMIN}.COLUMN_DATEARCHIVED"), "Date Archived")),
        ("Parent.Name".into(), e.translate(&format!("{ARCHIVE_ADMIN}.COLUMN_ORIGIN"), "Origin")),
        ("Author.Name".into(), e.translate(&format!("{ARCHIVE_ADMIN}.COLUMN_ARCHIVEDBY"), "Archived By")),
    ];
    // ucfirst($val ?: $item->i18n_singular_name())
    let category: Formatter = Rc::new(|_v, rec, _r| {
        let val = match rec.field("appCategory") {
            Value::Null => String::new(),
            v => v.raw(_r),
        };
        let val = if val.is_empty() { rec.field("i18n_singular_name").raw(_r) } else { val };
        raw2xml(&ucfirst(&val))
    });
    // DBDatetime::create_field('Datetime', $val)->Ago()
    let ago: Formatter = Rc::new(|_v, rec, r| match rec.field("LastEdited") {
        Value::Null => String::new(),
        v => v.call("ago", &[], r).map(|a| raw2xml(&a.raw(r))).unwrap_or_default(),
    });
    columns.field_formatting = vec![("appCategory".into(), category), ("LastEdited".into(), ago)];

    let mut config = archive_config(columns);
    // removeComponentsByType(GridFieldRestoreAction::class); addComponent(new GridFieldFileRestoreAction())
    config.retain(|c| c.class() != versioned::grid_field_restore_action::CLASS);
    config.push(Rc::new(GridFieldFileRestoreAction::new()) as Rc<dyn GridFieldComponent>);

    let mut gf = model_admin::grid_field(lam, "Files", action, FILE, config, r)?;
    gf.title = None;
    Some(gf)
}

/// ucfirst() of a string
fn ucfirst(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

/// i18n_singular_name() of a File class
fn singular_name(class: &str, r: &Renderer) -> String {
    let default = match class.rsplit('\\').next().unwrap_or(class) {
        "Image" => "Image",
        "Folder" => "Folder",
        _ => "File",
    };
    r.engine.translate(&format!("{class}.SINGULARNAME"), default)
}

/// Versioned::getRemovedFromDraft(File::class)->sort('LastEdited DESC')->filterByCallback(canView()): the latest
/// version of each file missing from the draft table
pub fn model_list(lam: &Rc<LeftAndMain>, r: &Renderer) -> Option<(GridModel, Vec<Rc<dyn GridRecord>>)> {
    let e = r.engine;
    let store = &lam.st.store;
    let base = &store.base_path;
    let sql = "SELECT v.`RecordID`, v.`ClassName`, v.`Name`, v.`Title`, v.`FileFilename`, v.`FileHash`, v.`ParentID`, v.`CanViewType`, \
               v.`CanEditType`, v.`Version`, v.`LastEdited`, v.`Created`, \
               TRIM(CONCAT(COALESCE(m.`FirstName`, ''), ' ', COALESCE(m.`Surname`, ''))) AS `AuthorName`, m.`ID` AS `AuthorExists`, \
               lv.`ID` AS `OnLive` \
               FROM `File_Versions` v \
               LEFT JOIN `File` d ON d.`ID` = v.`RecordID` \
               LEFT JOIN `Member` m ON m.`ID` = v.`AuthorID` \
               LEFT JOIN `File_Live` lv ON lv.`ID` = v.`RecordID` \
               WHERE d.`ID` IS NULL \
               AND v.`Version` = (SELECT MAX(l.`Version`) FROM `File_Versions` l WHERE l.`RecordID` = v.`RecordID`) \
               ORDER BY v.`LastEdited` DESC, v.`RecordID` ASC";
    let rows = store.prepared(sql, &[]).ok()?;
    let get = |row: &Vec<(String, PhpValue)>, k: &str| row.iter().find(|(c, _)| c == k).map(|(_, v)| v.clone()).unwrap_or(PhpValue::Null);
    // the names of the records removed from draft (the Parent relation keeps the removed_from_draft mode)
    let removed: HashMap<i64, String> =
        rows.iter().map(|row| (get(row, "RecordID").as_int().unwrap_or(0), get(row, "Name").as_str().unwrap_or("").to_string())).collect();
    let mut list: Vec<Rc<dyn GridRecord>> = vec![];
    for row in &rows {
        let text = |k: &str| match get(row, k) {
            PhpValue::Null => Value::Null,
            v => Value::varchar(v.to_php_string()),
        };
        let opt = |k: &str| get(row, k).as_str().map(str::to_string);
        let class = get(row, "ClassName").as_str().unwrap_or(FILE).to_string();
        let file = assets::File {
            id: get(row, "RecordID").as_int().unwrap_or(0),
            class_name: class.clone(),
            name: opt("Name"),
            title: opt("Title"),
            filename: opt("FileFilename"),
            hash: opt("FileHash"),
            parent_id: get(row, "ParentID").as_int().unwrap_or(0),
            can_view_type: opt("CanViewType"),
            version: get(row, "Version").as_int().unwrap_or(0),
            can_edit_type: opt("CanEditType"),
            last_edited: opt("LastEdited"),
            created: opt("Created"),
        };
        // filterByCallback(fn ($item) => $item->canView())
        if !file.can_view(store) {
            continue;
        }
        let parent_name = removed.get(&file.parent_id).map(|n| Value::varchar(n.clone())).unwrap_or(Value::Null);
        let author = if get(row, "AuthorExists").is_null() { Value::Null } else { text("AuthorName") };
        let category = file.app_category().map(Value::text).unwrap_or(Value::Null);
        let last_edited = get(row, "LastEdited").as_str().and_then(parse_date).map(Value::Datetime).unwrap_or(Value::Null);
        let fields = vec![
            ("Name".to_string(), text("Name")),
            ("Title".to_string(), text("Title")),
            ("appCategory".to_string(), category),
            ("i18n_singular_name".to_string(), Value::text(singular_name(&class, r))),
            ("LastEdited".to_string(), last_edited),
            ("Parent.Name".to_string(), parent_name),
            ("Author.Name".to_string(), author),
            // GridFieldFileRestoreAction: $record instanceof File && $record->exists()
            (FILE_EXISTS_FIELD.to_string(), Value::Bool(file.exists_record(base))),
        ];
        let flag = removed_from_draft_flag(e, !get(row, "OnLive").is_null());
        list.push(Rc::new(ArchivedRecord { record: ArrayRecord::new(file.id, &class, fields), flag }));
    }
    let model = GridModel {
        class: FILE.into(),
        plural_name: e.translate(&format!("{FILE}.PLURALNAME"), "Files"),
        summary_fields: vec![],
        // File.searchable_fields (Name, Title) and the LastEdited date range
        searchable_fields: vec!["Name".into(), "Title".into(), "LastEdited".into()],
        // an ArrayList sorts by any column
        sortable: vec!["Name".into(), "appCategory".into(), "LastEdited".into(), "Parent.Name".into(), "Author.Name".into()],
        filterable: vec!["Name".into(), "Title".into(), "LastEdited".into()],
        general_search_field: "q".into(),
        require_sudo_mode: false,
        search_fields: vec![],
    };
    Some((model, list))
}
