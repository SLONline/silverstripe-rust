//! `SilverStripe\VersionedAdmin\ArchiveAdmin` (versioned-admin/src/ArchiveAdmin.php) – archived records of versioned models,
//! with SiteTreeArchiveExtension (versioned-admin/src/Extensions/SiteTreeArchiveExtension.php)
//! providing the Pages list and FileArchiveExtension (extensions/file_archive_extension.rs) the Files list
//! (only with keep_archived_assets).

use framework::search::search_context::{SearchFieldKind, SearchFieldSpec};
use std::collections::HashMap;
use std::rc::Rc;

use admin::admin_controller::{AdminClass, ManagedModel, RequiredPermissionCodes};
use admin::left_and_main::LeftAndMain;
use admin::model_admin::{self, sanitise_class_name, MODEL_ADMIN};
use framework::array_data::ArrayData;
use framework::control::{join_links, parse_query};
use framework::forms::grid_field::grid_field::{ArrayRecord, GridFieldComponent, GridFieldList, GridModel, GridRecord};
use framework::forms::grid_field::grid_field_data_columns::{Formatter, GridFieldDataColumns};
use framework::forms::grid_field::{
    grid_field_action_menu::GridFieldActionMenu, grid_field_button_row::GridFieldButtonRow, grid_field_detail_form::GridFieldDetailForm,
    grid_field_filter_header::GridFieldFilterHeader, grid_field_page_count::GridFieldPageCount, grid_field_paginator::GridFieldPaginator,
    grid_field_sortable_header::GridFieldSortableHeader, grid_field_toolbar_header::GridFieldToolbarHeader,
    grid_field_view_button::GridFieldViewButton,
};
use framework::forms::{FieldKind, Form, FormField};
use framework::php_serialize::PhpValue;
use framework::view::dbfield::parse_date;
use framework::view::render::Renderer;
use framework::view::value::{raw2xml, Value};
use versioned::grid_field_restore_action::{GridFieldRestoreAction, RESTORE_TO_ROOT_FIELD};

use crate::extensions::file_archive_extension;

/// The PHP class name of ArchiveAdmin.
pub const ARCHIVE_ADMIN: &str = "SilverStripe\\VersionedAdmin\\ArchiveAdmin";
const SITE_TREE: &str = "SilverStripe\\CMS\\Model\\SiteTree";
const FILE: &str = "SilverStripe\\Assets\\File";
const FOLDER: &str = "SilverStripe\\Assets\\Folder";
const IMAGE: &str = "SilverStripe\\Assets\\Image";

/// The admin class of the Archive section (`admin/archive`).
pub static CLASS: AdminClass = AdminClass {
    class: ARCHIVE_ADMIN,
    parent: MODEL_ADMIN,
    url_segment: Some("archive"),
    url_rule: "/$ModelClass/$Action",
    menu_title: Some("Archive"),
    menu_priority: -0.5,
    menu_icon_class: Some("font-icon-box"),
    // `[]`: CMS_ACCESS_ArchiveAdmin
    required_permission_codes: RequiredPermissionCodes::Default,
    lookup: Some(lookup),
    edit_form: Some(edit_form),
    action: Some(handle_action),
    sub_url_handler: Some(handle_sub_url),
    managed_models: &MANAGED_MODELS,
    managed_models_fn: Some(managed_models),
    model_list: Some(model_list),
    // $showSearchForm = false
    show_search_form: false,
    ..AdminClass::BASE
};

/// getManagedModels(): the versioned DataObject classes (getVersionedModels()), SiteTree first
/// (ArchiveAdmin::init() defaults to it); titles are ucfirst(i18n_plural_name())
pub static MANAGED_MODELS: [ManagedModel; 5] = [
    SITE_TREE_MODELS[0],
    SITE_TREE_MODELS[1],
    SITE_TREE_MODELS[2],
    SITE_TREE_MODELS[3],
    SITE_TREE_MODELS[4],
];

/// getManagedModels() with keep_archived_assets: the File classes are versioned models too
static MANAGED_MODELS_WITH_FILES: [ManagedModel; 8] = [
    SITE_TREE_MODELS[0],
    SITE_TREE_MODELS[1],
    SITE_TREE_MODELS[2],
    SITE_TREE_MODELS[3],
    SITE_TREE_MODELS[4],
    ManagedModel { tab: FILE, data_class: FILE, title: ("SilverStripe\\Assets\\File.PLURALNAME", "Files") },
    ManagedModel { tab: FOLDER, data_class: FOLDER, title: ("SilverStripe\\Assets\\Folder.PLURALNAME", "Folders") },
    ManagedModel { tab: IMAGE, data_class: IMAGE, title: ("SilverStripe\\Assets\\Image.PLURALNAME", "Images") },
];

/// getManagedModels(): the versioned models (getVersionedModels()) without those of disabled ArchiveViewProviders
fn managed_models() -> &'static [ManagedModel] {
    if file_archive_extension::is_archive_field_enabled() {
        &MANAGED_MODELS_WITH_FILES
    } else {
        &MANAGED_MODELS
    }
}

const SITE_TREE_MODELS: [ManagedModel; 5] = [
    ManagedModel { tab: SITE_TREE, data_class: SITE_TREE, title: ("SilverStripe\\CMS\\Model\\SiteTree.PLURALNAME", "Pages") },
    ManagedModel { tab: "Page", data_class: "Page", title: ("Page.PLURALNAME", "Pages") },
    ManagedModel {
        tab: "SilverStripe\\ErrorPage\\ErrorPage",
        data_class: "SilverStripe\\ErrorPage\\ErrorPage",
        title: ("SilverStripe\\ErrorPage\\ErrorPage.PLURALNAME", "Error Pages"),
    },
    ManagedModel {
        tab: "SilverStripe\\CMS\\Model\\RedirectorPage",
        data_class: "SilverStripe\\CMS\\Model\\RedirectorPage",
        title: ("SilverStripe\\CMS\\Model\\RedirectorPage.PLURALNAME", "Redirector Pages"),
    },
    ManagedModel {
        tab: "SilverStripe\\CMS\\Model\\VirtualPage",
        data_class: "SilverStripe\\CMS\\Model\\VirtualPage",
        title: ("SilverStripe\\CMS\\Model\\VirtualPage.PLURALNAME", "Virtual Pages"),
    },
];

/// The archive list of a model class (`ClassInfo::hasMethod($classInst, 'getArchiveField')`): the SiteTree classes
/// (SiteTreeArchiveExtension) and the File classes (FileArchiveExtension)
#[derive(Clone, Copy, PartialEq)]
enum ArchiveField {
    Pages,
    Files,
}

impl ArchiveField {
    fn of(class: &str) -> Option<ArchiveField> {
        if SITE_TREE_MODELS.iter().any(|m| m.data_class == class) {
            Some(ArchiveField::Pages)
        } else if [FILE, FOLDER, IMAGE].contains(&class) {
            Some(ArchiveField::Files)
        } else {
            None
        }
    }

    /// the GridField name
    fn name(self) -> &'static str {
        match self {
            ArchiveField::Pages => "Pages",
            ArchiveField::Files => "Files",
        }
    }

    /// the class of the list (createArchiveGridField($title, $class))
    fn list_class(self) -> &'static str {
        match self {
            ArchiveField::Pages => SITE_TREE,
            ArchiveField::Files => FILE,
        }
    }
}

fn others_requested(lam: &LeftAndMain) -> Option<String> {
    parse_query(lam.st.req.query.as_deref().unwrap_or("")).into_iter().find(|(k, _)| k == "others").map(|(_, v)| v)
}

/// ArchiveAdmin::Breadcrumbs(): ModelAdmin's, the first item titled with the menu title
pub fn breadcrumbs(lam: &LeftAndMain, r: &Renderer) -> Vec<(String, Option<String>)> {
    let mut items = model_admin::breadcrumbs(lam, r);
    if let Some(first) = items.first_mut() {
        first.0 = admin::left_and_main::menu_title(lam.class, r.engine, true);
    }
    items
}

fn lookup(lam: &Rc<LeftAndMain>, name: &str, _args: &[Value], r: &Renderer) -> Option<Value> {
    match name {
        "breadcrumbs" => {
            let items: Vec<Value> = breadcrumbs(lam, r)
                .into_iter()
                .map(|(title, link)| ArrayData::new([("Title", Value::text(title)), ("Link", link.map(Value::text).unwrap_or(Value::Null))]).value())
                .collect();
            Some(Value::List(Rc::new(items)))
        }
        // getManagedModelTabs(): the enabled ArchiveViewProvider classes (Pages, Files); "Other" only when
        // other versioned models exist (none here); the first tab is always a link
        "managedmodeltabs" | "getmanagedmodeltabs" => {
            let others = others_requested(lam).is_some();
            let current = model_admin::model_class(lam);
            let mut main = vec![(SITE_TREE, r.engine.translate("SilverStripe\\CMS\\Model\\SiteTree.PLURALNAME", "Pages"))];
            if file_archive_extension::is_archive_field_enabled() {
                main.push((FILE, r.engine.translate("SilverStripe\\Assets\\File.PLURALNAME", "Files")));
            }
            let tabs: Vec<Value> = main
                .into_iter()
                .enumerate()
                .map(|(i, (class, title))| {
                    let is_current = i > 0 && current == Some(class) && !others;
                    ArrayData::new([
                        ("Title", Value::text(title)),
                        ("ClassName", Value::text(class)),
                        ("Link", Value::text(lam.class.link(&sanitise_class_name(class)))),
                        ("LinkOrCurrent", Value::text(if is_current { "current" } else { "link" })),
                    ])
                    .value()
                })
                .collect();
            Some(Value::List(Rc::new(tabs)))
        }
        _ => None,
    }
}

/// `$ModelClass/EditForm/field/Pages`: FormRequestHandler::handleField() → GridField::index() (the field URLs
/// with an item go on to ModelAdmin)
fn handle_action(lam: &Rc<LeftAndMain>, action: &str, params: &[&str], r: &Renderer) -> Option<framework::control::Response> {
    use admin::admin_root_controller::{grid_field_index, html_response, is_grid_field_index};
    if !action.eq_ignore_ascii_case("EditForm") || params.len() <= 2 {
        return None;
    }
    let ["field", name, idx @ ..] = &params[2..] else { return None };
    if !is_grid_field_index(idx) {
        return None;
    }
    let form = Rc::new(edit_form(lam, r));
    let list_name = model_admin::model_class(lam).and_then(ArchiveField::of).map(ArchiveField::name);
    // the GridField is the literal field of the same name; another field: the empty result of handleField()
    let Some(field) = form.fields.iter().find(|f| f.name == *name && Some(f.name.as_str()) == list_name).cloned() else {
        return idx.is_empty().then(|| html_response(200, String::new()));
    };
    Some(grid_field_index(lam, r, || field.content.clone(), || framework::view::value::ViewData::for_template(&framework::forms::FormRef(form.clone()), r)))
}

/// `$ModelClass/EditForm/field/Pages/item/<ID>…`: the archived record's item request (the other field URLs go on to
/// ModelAdmin)
fn handle_sub_url(lam: &Rc<LeftAndMain>, action: &str, params: &[&str], r: &Renderer, session: &mut framework::control::session::Session) -> Option<framework::control::Response> {
    if !action.eq_ignore_ascii_case("EditForm") || params.len() <= 2 {
        return None;
    }
    let model = model_admin::managed_models(lam.class).iter().find(|m| Some(m.data_class) == model_admin::model_class(lam))?;
    let others = others_requested(lam).is_some_and(|v| !v.is_empty() && v != "0");
    let kind = ArchiveField::of(model.data_class).filter(|_| !others)?;
    // GridField::index() of the archive GridField: gridFieldAlterAction()'s CSRF check comes first
    if matches!(&params[2..], [f, p] if f.eq_ignore_ascii_case("field") && *p == kind.name()) {
        let st = &lam.st;
        let token = st.header("x-securityid").map(|s| s.to_string()).or_else(|| st.http.request_var("SecurityID"));
        if st.security_id.is_empty() || token.as_deref() != Some(st.security_id.as_str()) {
            let message = r.engine.t(
                "SilverStripe\\Forms\\Form.CSRF_FAILED_MESSAGE",
                "There seems to have been a technical problem. Please click the back button, refresh your browser, and try again.",
                &[],
            );
            return Some(admin::admin_root_controller::error_response(lam, r, 400, &message));
        }
        return None;
    }
    // GridFieldFilterHeader's `SearchForm` (and the other component URLs) of the archive GridField
    if let ["field", name, sub, rest @ ..] = &params[2..] {
        if *name == kind.name() && *sub != "item" {
            let action = join_links(&[&lam.class.link(&sanitise_class_name(model.data_class)), "EditForm"]);
            let gf = archive_grid_field(lam, kind, &action, r)?;
            return Some(model_admin::grid_field_sub_url(lam, &gf, sub, rest, r));
        }
    }
    let ["field", name, "item", id, tail @ ..] = &params[2..] else { return None };
    if *name != kind.name() {
        return None;
    }
    let action = join_links(&[&lam.class.link(&sanitise_class_name(model.data_class)), "EditForm"]);
    let gf = archive_grid_field(lam, kind, &action, r)?;
    Some(crate::extensions::archive_restore_action::handle_item(lam, gf, kind.list_class(), model.tab, id, tail, r, session))
}

/// ArchiveAdmin::getEditForm()
fn edit_form(lam: &Rc<LeftAndMain>, r: &Renderer) -> Form {
    let model_class = model_admin::model_class(lam).unwrap_or(SITE_TREE);
    let action = join_links(&[&lam.class.link(&sanitise_class_name(model_class)), "EditForm"]);
    let others = others_requested(lam).is_some_and(|v| !v.is_empty() && v != "0");

    let mut fields = vec![];
    if let Some(kind) = ArchiveField::of(model_class).filter(|_| !others) {
        let Some(html) = archive_field(lam, kind, &action, r) else { return lam.empty_form() };
        fields.push(FormField::literal(kind.name(), &html));
    } else {
        // getOtherModelSelectorField(): no other versioned models
        fields.push(FormField::literal("OtherDropdown", &other_model_selector(lam, r)));
    }
    fields.push(FormField::new(FieldKind::Hidden, "SecurityID", None, Some(&lam.st.security_id), "Form_EditForm"));
    let mut form = Form::new(&["SilverStripe\\Forms\\Form"], "Form_EditForm", &action, fields, vec![]);
    form.template = Some(lam.get_templates_with_suffix("_EditForm"));
    form.set_attribute("data-pjax-fragment", "CurrentForm");
    form.add_extra_class(&format!("ArchiveAdmin discardchanges cms-edit-form cms-panel-padded center flexbox-area-grow {}", lam.base_css_classes()));
    form.controller = Some(lam.value());
    restore_form_state(lam, &mut form);
    form
}

/// Form::__construct(): restoreFormState() – loadMessagesFrom() appends the form-level messages of the session
/// result (merged as FormMessage::appendMessage() does); forTemplate() clears the form state
fn restore_form_state(lam: &LeftAndMain, form: &mut Form) {
    use framework::forms::validation::{ValidationResult, CAST_HTML};
    let restored = lam.edit_form_session_result.borrow_mut().take();
    let Some(result) = restored.and_then(|v| ValidationResult::parse(&v.to_php_string())) else { return };
    for m in result.messages.iter().filter(|m| m.field_name.is_empty() && !m.message.is_empty()) {
        let html = m.cast == CAST_HTML;
        match form.message.as_mut() {
            Some(current) if form.message_type == m.message_type && form.message_cast_html == html => {
                if !current.contains(&m.message) {
                    // "<br />" – the HTMLFragment of the message re-serialises it as "<br>"
                    current.push_str(if html { "<br>" } else { "\n" });
                    current.push_str(&m.message);
                }
            }
            _ => {
                form.message = Some(m.message.clone());
                form.message_type = m.message_type.clone();
                form.message_cast_html = html;
            }
        }
    }
    lam.session_clears.borrow_mut().extend(["FormInfo.Form_EditForm.result".to_string(), "FormInfo.Form_EditForm.data".to_string()]);
}

/// getOtherModelSelectorField() rendered by DropdownField_holder (no options: every versioned
/// class has an archive tab)
fn other_model_selector(lam: &LeftAndMain, r: &Renderer) -> String {
    let e = r.engine;
    let title = e.translate(&format!("{ARCHIVE_ADMIN}.SELECT_TYPE"), "Select a content type");
    let empty = e.translate(&format!("{ARCHIVE_ADMIN}.SELECT_EMPTY"), "Select…");
    format!(
        "<div id=\"Form_EditForm_OtherDropdown_Holder\" class=\"form-group field dropdown other-model-selector\">\n    \n        <label for=\"Form_EditForm_OtherDropdown\" id=\"title-Form_EditForm_OtherDropdown\" class=\"form-label form__field-label\">{}</label>\n    \n    <div class=\"form__field-holder\">\n        <select name=\"OtherDropdown\" class=\"dropdown other-model-selector\" id=\"Form_EditForm_OtherDropdown\" data-others-archive-url=\"{}\">\n\n\t<option value=\"\"\n\t\t\n\t\t\n\t\t>{}\n\t</option>\n\n</select>\n        \n        \n    </div>\n    \n</div>\n",
        raw2xml(&title),
        raw2xml(&lam.class.link("/")),
        raw2xml(&empty)
    )
}

/// createArchiveGridField(): GridFieldConfig_Base + DetailForm, ViewButton, RestoreAction,
/// ActionMenu
pub(crate) fn archive_config(columns: GridFieldDataColumns) -> Vec<Rc<dyn GridFieldComponent>> {
    vec![
        Rc::new(GridFieldToolbarHeader),
        Rc::new(GridFieldButtonRow::new("before")),
        Rc::new(GridFieldSortableHeader::default()),
        Rc::new(GridFieldFilterHeader::default()),
        Rc::new(columns),
        Rc::new(GridFieldPageCount::new("toolbar-header-right")),
        Rc::new(GridFieldPaginator::new(None)),
        Rc::new(GridFieldDetailForm::default()),
        Rc::new(GridFieldViewButton::default()),
        Rc::new(GridFieldRestoreAction::default()),
        Rc::new(GridFieldActionMenu),
    ]
}

/// getArchiveField() of the model class, rendered
fn archive_field(lam: &Rc<LeftAndMain>, kind: ArchiveField, action: &str, r: &Renderer) -> Option<String> {
    let gf = Rc::new(archive_grid_field(lam, kind, action, r)?);
    let html = gf.field_holder(r);
    lam.session_writes.borrow_mut().extend(gf.session_writes.borrow_mut().drain(..));
    Some(html)
}

/// getArchiveField() of the model class
fn archive_grid_field(lam: &Rc<LeftAndMain>, kind: ArchiveField, action: &str, r: &Renderer) -> Option<framework::forms::grid_field::grid_field::GridField> {
    match kind {
        ArchiveField::Pages => site_tree_archive_grid_field(lam, action, r),
        ArchiveField::Files => file_archive_extension::get_archive_field(lam, action, r),
    }
}

/// SiteTreeArchiveExtension::getArchiveField(): the "Pages" GridField
fn site_tree_archive_grid_field(lam: &Rc<LeftAndMain>, action: &str, r: &Renderer) -> Option<framework::forms::grid_field::grid_field::GridField> {
    let e = r.engine;
    let mut columns = GridFieldDataColumns::default();
    columns.display_fields = vec![
        ("Title".into(), e.translate("SilverStripe\\CMS\\Model\\SiteTree.PAGETITLE", "Page name")),
        ("i18n_singular_name".into(), e.translate(&format!("{ARCHIVE_ADMIN}.COLUMN_TYPE"), "Type")),
        ("LastEdited".into(), e.translate(&format!("{ARCHIVE_ADMIN}.COLUMN_DATEARCHIVED"), "Date Archived")),
        ("ParentID".into(), e.translate(&format!("{ARCHIVE_ADMIN}.COLUMN_ORIGIN"), "Origin")),
        ("Author.Name".into(), e.translate(&format!("{ARCHIVE_ADMIN}.COLUMN_ARCHIVEDBY"), "Archived By")),
    ];
    // the breadcrumb of the parent page (getBreadcrumbItems(2)) and LastEdited->Ago()
    let origin: Formatter = Rc::new(|_v, rec, _r| match rec.field("Origin") {
        Value::Null => String::new(),
        v => v.raw(_r),
    });
    let ago: Formatter = Rc::new(|_v, rec, r| match rec.field("LastEdited") {
        Value::Null => String::new(),
        v => v.call("ago", &[], r).map(|a| raw2xml(&a.raw(r))).unwrap_or_default(),
    });
    columns.field_formatting = vec![("ParentID".into(), origin), ("LastEdited".into(), ago)];

    let mut gf = model_admin::grid_field(lam, "Pages", action, SITE_TREE, archive_config(columns), r)?;
    gf.title = None;
    Some(gf)
}

/// Versioned::getRemovedFromDraft(SiteTree::class)->sort('LastEdited DESC'): the latest version
/// (including the archive version) of each record missing from the draft table
fn model_list(lam: &Rc<LeftAndMain>, class: &str, r: &Renderer) -> Option<(GridModel, GridFieldList)> {
    let (model, records) = if class == FILE { file_archive_extension::model_list(lam, r)? } else { removed_from_draft(lam, class, r)? };
    // an ArrayList: the versions are read with their latest version and author, filtered by canView()
    Some((model, records.into()))
}

/// The records of model_list(): the latest version of each SiteTree record removed from draft
fn removed_from_draft(lam: &Rc<LeftAndMain>, _class: &str, r: &Renderer) -> Option<(GridModel, Vec<Rc<dyn GridRecord>>)> {
    let e = r.engine;
    let store = &lam.st.store;
    let sql = "SELECT v.\"RecordID\", v.\"ClassName\", v.\"Title\", v.\"Content\", v.\"LastEdited\", v.\"ParentID\", \
               TRIM(CONCAT(COALESCE(m.\"FirstName\", ''), ' ', COALESCE(m.\"Surname\", ''))) AS \"AuthorName\", m.\"ID\" AS \"AuthorExists\", \
               lv.\"ID\" AS \"OnLive\" \
               FROM \"SiteTree_Versions\" v \
               LEFT JOIN \"SiteTree\" d ON d.\"ID\" = v.\"RecordID\" \
               LEFT JOIN \"Member\" m ON m.\"ID\" = v.\"AuthorID\" \
               LEFT JOIN \"SiteTree_Live\" lv ON lv.\"ID\" = v.\"RecordID\" \
               WHERE d.\"ID\" IS NULL \
               AND v.\"Version\" = (SELECT MAX(l.\"Version\") FROM \"SiteTree_Versions\" l WHERE l.\"RecordID\" = v.\"RecordID\") \
               ORDER BY v.\"LastEdited\" DESC, v.\"RecordID\" ASC";
    let rows = store.prepared(&sql.replace('"', "`"), &[]).ok()?;
    // draft pages for the Origin breadcrumbs: ID → (ParentID, URLSegment)
    let mut pages: HashMap<i64, (i64, String)> = HashMap::new();
    if let Ok(p) = store.prepared("SELECT `ID`, `ParentID`, `URLSegment` FROM `SiteTree`", &[]) {
        for row in p {
            let get = |k: &str| row.iter().find(|(c, _)| c == k).map(|(_, v)| v.clone()).unwrap_or(PhpValue::Null);
            pages.insert(get("ID").as_int().unwrap_or(0), (get("ParentID").as_int().unwrap_or(0), get("URLSegment").as_str().unwrap_or("").to_string()));
        }
    }
    let list = rows
        .into_iter()
        .map(|row| {
            let get = |k: &str| row.iter().find(|(c, _)| c == k).map(|(_, v)| v.clone()).unwrap_or(PhpValue::Null);
            let text = |k: &str| match get(k) {
                PhpValue::Null => Value::Null,
                v => Value::varchar(v.to_php_string()),
            };
            let class = get("ClassName").as_str().unwrap_or(SITE_TREE).to_string();
            let parent_id = get("ParentID").as_int().unwrap_or(0);
            let parent_exists = pages.contains_key(&parent_id);
            let origin = if parent_exists { Value::text(breadcrumb(&pages, parent_id)) } else { Value::Null };
            let last_edited = get("LastEdited").as_str().and_then(parse_date).map(Value::Datetime).unwrap_or(Value::Null);
            let author = if get("AuthorExists").is_null() { Value::Null } else { text("AuthorName") };
            let fields = vec![
                ("Title".to_string(), text("Title")),
                ("Content".to_string(), text("Content")),
                ("i18n_singular_name".to_string(), Value::text(singular_name(&class, r))),
                ("LastEdited".to_string(), last_edited),
                ("ParentID".to_string(), Value::Int(parent_id)),
                ("Author.Name".to_string(), author),
                ("Origin".to_string(), origin),
                // RestoreAction::shouldRestoreToRoot(): the parent is not in draft
                (RESTORE_TO_ROOT_FIELD.to_string(), Value::Bool(parent_id != 0 && !parent_exists)),
            ];
            // getStatusFlags(): archived, or deleted from draft but still published
            let flag = removed_from_draft_flag(e, !get("OnLive").is_null());
            Rc::new(ArchivedRecord { record: ArrayRecord::new(get("RecordID").as_int().unwrap_or(0), &class, fields), flag }) as Rc<dyn GridRecord>
        })
        .collect();
    let model = GridModel {
        class: SITE_TREE.into(),
        plural_name: e.translate("SilverStripe\\CMS\\Model\\SiteTree.PLURALNAME", "Pages"),
        summary_fields: vec![],
        // SiteTree.searchable_fields without FilterClass; LastEdited replaced by a date range
        searchable_fields: vec!["Title".into(), "Content".into(), "LastEdited".into()],
        sortable: vec!["Title".into(), "LastEdited".into(), "ParentID".into()],
        filterable: vec!["Title".into(), "Content".into(), "LastEdited".into(), "ParentID".into()],
        general_search_field: "q".into(),
        require_sudo_mode: false,
        search_fields: site_tree_search_fields(e),
    };
    Some((model, list))
}

/// SiteTree::scaffoldSearchFields() as createArchiveGridField() leaves it: the "Page type" dropdown
/// (ClassInfo::getValidSubClasses(SiteTree) with their singular names), the fields only the general search
/// uses (HiddenField), and "LastEdited" replaced by a "Date Archived" range at the end
fn site_tree_search_fields(e: &framework::view::Engine) -> Vec<SearchFieldSpec> {
    let t = |k: &str, d: &str| e.translate(&format!("{SITE_TREE}.{k}"), d);
    let page_types = framework::core::class_info::ClassInfo::subclasses_for(SITE_TREE, false)
        .into_iter()
        .map(|class| {
            let short = class.rsplit('\\').next().unwrap_or(&class).to_string();
            let title = e.translate(&format!("{class}.SINGULARNAME"), &split_camel_case(&short));
            (class, title)
        })
        .collect();
    vec![
        SearchFieldSpec::new("ClassName", &t("PAGETYPE", "Page type"), SearchFieldKind::Dropdown { source: page_types }),
        SearchFieldSpec::new("Title", &t("PAGETITLE", "Page name"), SearchFieldKind::Hidden),
        SearchFieldSpec::new("URLSegment", &t("URLSegment", "URL segment"), SearchFieldKind::Hidden),
        SearchFieldSpec::new("MenuTitle", &t("MENUTITLE", "Navigation label"), SearchFieldKind::Hidden),
        SearchFieldSpec::new("Content", &t("Content", "Content"), SearchFieldKind::Hidden),
        SearchFieldSpec::new("LastEdited", &e.translate(&format!("{ARCHIVE_ADMIN}.COLUMN_DATEARCHIVED"), "Date Archived"), SearchFieldKind::DateRange),
    ]
}

/// DataObject::singular_name() default: the short class name with spaces before capitals
fn split_camel_case(s: &str) -> String {
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && c.is_uppercase() {
            out.push(' ');
        }
        out.push(c);
    }
    out
}

pub(crate) const VERSIONED: &str = "SilverStripe\\Versioned\\Versioned";

/// An archived version in the list, with its status flag badge
pub(crate) struct ArchivedRecord {
    pub(crate) record: ArrayRecord,
    pub(crate) flag: (&'static str, String, String),
}

/// getStatusFlags() of a record removed from draft: archived, or still published
pub(crate) fn removed_from_draft_flag(e: &framework::view::Engine, on_live: bool) -> (&'static str, String, String) {
    if on_live {
        (
            "removedfromdraft",
            e.translate(&format!("{VERSIONED}.FLAG_ONLIVEONLY_SHORT"), "On live only"),
            e.translate(&format!("{VERSIONED}.FLAG_ONLIVEONLYSHORT_HELP"), "Item is published, but has been deleted from draft"),
        )
    } else {
        (
            "archived",
            e.translate(&format!("{VERSIONED}.FLAG_ARCHIVED_SHORT"), "Archived"),
            e.translate(&format!("{VERSIONED}.FLAG_ARCHIVED_HELP"), "Item is removed from draft and live"),
        )
    }
}

impl GridRecord for ArchivedRecord {
    fn id(&self) -> i64 {
        self.record.id()
    }
    fn class_name(&self) -> String {
        self.record.class_name()
    }
    fn field(&self, name: &str) -> Value {
        self.record.field(name)
    }
    fn can_view(&self) -> bool {
        self.record.can_view()
    }
    fn can_edit(&self) -> bool {
        self.record.can_edit()
    }
    fn can_delete(&self) -> bool {
        self.record.can_delete()
    }
    /// DataObject::getStatusFlagMarkup()
    fn status_flag_markup(&self, css_class: &str) -> String {
        let (class, text, title) = &self.flag;
        let mut classes = format!("badge status-{class}");
        if !css_class.is_empty() {
            classes.push(' ');
            classes.push_str(css_class);
        }
        format!("<span class=\"{classes}\" title=\"{}\">{}</span>", raw2xml(title), raw2xml(text))
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

/// '../' + the URL segments of getBreadcrumbItems(2) of the parent page
fn breadcrumb(pages: &HashMap<i64, (i64, String)>, id: i64) -> String {
    let mut segs = vec![];
    let mut cur = id;
    while let Some((parent, seg)) = pages.get(&cur) {
        segs.push(seg.clone());
        if segs.len() == 2 {
            break;
        }
        cur = *parent;
    }
    segs.reverse();
    let mut s = "../".to_string();
    for seg in segs {
        s.push_str(&seg);
        s.push('/');
    }
    s
}

/// i18n_singular_name() of a page class
fn singular_name(class: &str, r: &Renderer) -> String {
    let short = class.rsplit('\\').next().unwrap_or(class);
    let default = match short {
        "SiteTree" | "Page" => "Page".to_string(),
        _ => {
            // DataObject::singular_name(): the class name split at capitals
            let mut s = String::new();
            for (i, ch) in short.chars().enumerate() {
                if i > 0 && ch.is_uppercase() {
                    s.push(' ');
                }
                s.push(ch);
            }
            s
        }
    };
    r.engine.translate(&format!("{class}.SINGULARNAME"), &default)
}
