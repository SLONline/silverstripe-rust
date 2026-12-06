//! `SilverStripe\AssetAdmin\Forms\AssetFormFactory` – the base of the file / image / folder edit form factories.
//!
//! The PHP class hierarchy is a trait: the methods a subclass overrides have defaults here that call the
//! free functions of this file (the `parent::` implementations). Only the admin form type (TYPE_ADMIN, the
//! fileEditForm) is ported; the insert-media / insert-link / select types are not.

use std::rc::Rc;

use admin::forms::unsaved_changes_indicator::UnsavedChangesIndicator;
use admin::left_and_main::LeftAndMain;
use assets::File;
use framework::control::join_links;
use framework::forms::checkbox_field::CheckboxField;
use framework::forms::field_group::FieldGroup;
use framework::forms::field_list::FieldList;
use framework::forms::form::{Form, SecurityToken, MERGE_AS_INTERNAL_VALUE};
use framework::forms::form_action::FormAction;
use framework::forms::form_field::{rc, FieldRc};
use framework::forms::header_field::HeaderField;
use framework::forms::hidden_field::HiddenField;
use framework::forms::optionset_field::OptionsetField;
use framework::forms::popover_field::PopoverField;
use framework::forms::form_field::FormFieldTrait;
use framework::forms::searchable_multi_dropdown_field::{SearchableDropdownSource, SearchableMultiDropdownField};
use framework::forms::tab::Tab;
use framework::forms::tab_set::TabSet;
use framework::forms::text_field::TextField;
use framework::forms::tree_dropdown_field::TreeDropdownField;
use framework::forms::tree_multiselect_field::TreeMultiselectField;
use framework::forms::validation::required_fields_validator::RequiredFieldsValidator;
use framework::orm::data_object::DataObject;
use framework::orm::DataStore;
use framework::php_serialize::PhpValue;
use framework::security::group::GroupTreeSource;
use framework::view::render::Renderer;
use framework::view::Engine;

use super::folder_tree_source::FolderTreeSource;
use super::preview_image_field::PreviewImageField;

/// The PHP class name of AssetFormFactory.
pub const CLASS: &str = "SilverStripe\\AssetAdmin\\Forms\\AssetFormFactory";
/// `AssetFormFactory::TYPE_INSERT_MEDIA`.
pub const TYPE_INSERT_MEDIA: &str = "insert-media";
/// `AssetFormFactory::TYPE_INSERT_LINK`.
pub const TYPE_INSERT_LINK: &str = "insert-link";
/// `AssetFormFactory::TYPE_SELECT`.
pub const TYPE_SELECT: &str = "select";
/// `AssetFormFactory::TYPE_ADMIN`.
pub const TYPE_ADMIN: &str = "admin";

/// The file record of the form: the ORM record (its fields are the form data) and the read model of the
/// assets crate (permissions, versions, the asset store)
pub struct AssetRecord {
    /// The ORM record.
    pub obj: DataObject,
    /// The File read model.
    pub file: File,
}

impl AssetRecord {
    /// `File::get()->byID($id)` on the current stage
    pub fn by_id(store: &DataStore, id: i64) -> Option<AssetRecord> {
        let obj = DataObject::get_by_id(store, assets::file::CLASS, id).ok().flatten()?;
        let file = File::by_id_in(store, store.stage, id)?;
        Some(AssetRecord { obj, file })
    }

    /// The record class.
    pub fn class(&self) -> &str {
        self.obj.class()
    }
    /// Whether the record is a Folder.
    pub fn is_folder(&self) -> bool {
        self.file.is_folder()
    }
    /// `$record instanceof Image`
    pub fn is_image(&self) -> bool {
        self.class() == assets::IMAGE_CLASS
    }
}

/// getForm()'s `$controller` and `$context`
pub struct Context<'a, 'r> {
    /// `$controller`.
    pub lam: &'a Rc<LeftAndMain>,
    /// The render context of the request.
    pub r: &'a Renderer<'r>,
    /// `$context['Record']`
    pub record: Option<&'a AssetRecord>,
    /// getFormType()
    pub type_: &'static str,
    /// `$context['RequireLinkText']` (`?requireLinkText` is set)
    pub require_link_text: bool,
    /// `$context['FileSelected']` (`?fileSelected` is set)
    pub file_selected: bool,
}

impl Context<'_, '_> {
    /// The request's data store.
    pub fn store(&self) -> &DataStore {
        &self.lam.st.store
    }
    /// The template engine.
    pub fn e(&self) -> &Engine {
        self.r.engine
    }
    /// Translates `key` with the default text.
    pub fn t(&self, key: &str, default: &str) -> String {
        self.r.engine.t(key, default, &[])
    }
}

/// `SilverStripe\AssetAdmin\Forms\AssetFormFactory`: the methods its subclasses override.
pub trait AssetFormFactory {
    /// `getFormFieldTabs()`.
    fn get_form_field_tabs(&self, cx: &Context) -> FieldRc {
        get_form_field_tabs(self, cx)
    }
    /// `getFormFieldDetailsTab()`.
    fn get_form_field_details_tab(&self, cx: &Context) -> Tab {
        get_form_field_details_tab(cx)
    }
    /// `getFormFields()`.
    fn get_form_fields(&self, cx: &Context) -> FieldList {
        get_form_fields(self, cx)
    }
    /// the `beforeExtending('updateFormFields')` callbacks of the subclasses
    fn update_form_fields(&self, _cx: &Context, _fields: &FieldList) {}
    /// `getSaveAction()`.
    fn get_save_action(&self, cx: &Context) -> Option<FieldRc> {
        get_save_action(cx)
    }
    /// `getFormActions()`.
    fn get_form_actions(&self, cx: &Context) -> FieldList {
        get_form_actions(self, cx)
    }
    /// `getPopoverActions()`.
    fn get_popover_actions(&self, cx: &Context) -> Vec<FieldRc> {
        get_popover_actions(cx)
    }
    /// getValidator(): the required fields
    fn get_validator_fields(&self, _cx: &Context) -> Vec<&'static str> {
        vec!["Name"]
    }
    /// the `beforeExtending('updateForm')` callbacks of the subclasses (before the record is loaded)
    fn update_form(&self, _cx: &Context, _form: &Rc<Form>) {}
    /// what getForm() of a subclass does after parent::getForm()
    fn after_get_form(&self, _cx: &Context, _form: &Rc<Form>) {}
}

/// AssetFormFactory::getForm(): the form with the record's data (readonly when the admin type can't edit it)
pub fn get_form<F: AssetFormFactory + ?Sized>(f: &F, cx: &Context, name: &str, form_action: &str) -> Rc<Form> {
    let fields = f.get_form_fields(cx);
    let actions = f.get_form_actions(cx);
    let validator = RequiredFieldsValidator::new(&f.get_validator_fields(cx));
    let token = SecurityToken { name: "SecurityID".into(), value: cx.lam.st.security_id.clone() };
    let form = Form::new(&[], name, Some(fields), Some(actions), Some(Box::new(validator)), Some(token));
    form.set_form_action(form_action);
    f.update_form(cx, &form);
    if let Some(record) = cx.record {
        load_data_from(&form, record);
        if cx.type_ == TYPE_ADMIN && !record.file.can_edit(cx.store()) {
            form.make_readonly();
        }
    }
    form.add_extra_class("form--fill-height form--padded");
    f.after_get_form(cx, &form);
    form
}

/// Form::loadDataFrom($record): the record's fields (the relations are set on their fields when they are built)
fn load_data_from(form: &Form, record: &AssetRecord) {
    let fields = record.obj.record();
    let data = PhpValue::assoc(fields.iter().map(|(k, v)| (k.as_str(), v.clone())).collect());
    form.load_data_from(&data, MERGE_AS_INTERNAL_VALUE, &[]);
}

/// AssetFormFactory::getFormFieldTabs()
pub fn get_form_field_tabs<F: AssetFormFactory + ?Sized>(f: &F, cx: &Context) -> FieldRc {
    rc(TabSet::new("Editor", None, vec![rc(f.get_form_field_details_tab(cx)), rc(get_form_field_security_tab(cx))]))
}

/// AssetFormFactory::getSaveAction()
pub fn get_save_action(cx: &Context) -> Option<FieldRc> {
    let record = cx.record?;
    if record.file.id <= 0 || !record.file.can_edit(cx.store()) {
        return None;
    }
    let save = cx.t(&format!("{CLASS}.SAVE"), "Save");
    let mut action = FormAction::new("save", &save);
    action.icon = Some("save".into());
    let action = rc(action);
    action.borrow_mut().as_dyn_mut().set_schema_state(&PhpValue::assoc(vec![(
        "data",
        PhpValue::assoc(vec![
            ("pristineTitle", PhpValue::Str(cx.t(&format!("{CLASS}.SAVED"), "Saved"))),
            ("pristineIcon", PhpValue::str("tick")),
            ("dirtyTitle", PhpValue::Str(save)),
            ("dirtyIcon", PhpValue::str("save")),
            ("pristineClass", PhpValue::str("btn-outline-primary")),
            ("dirtyClass", PhpValue::str("")),
        ]),
    )]));
    Some(action)
}

/// AssetFormFactory::getDeleteAction(): "Archive" when archived files are kept (FileArchiveExtension enabled)
pub fn get_delete_action(cx: &Context) -> Option<FieldRc> {
    let archive_files = versioned_admin::extensions::file_archive_extension::is_archive_field_enabled();
    let record = cx.record?;
    if record.file.id <= 0 || !record.file.can_delete(cx.store()) {
        return None;
    }
    let title = if archive_files {
        cx.t("SilverStripe\\AssetAdmin\\Controller\\AssetAdmin.ARCHIVE_BUTTON", "Archive")
    } else {
        cx.t("SilverStripe\\AssetAdmin\\Controller\\AssetAdmin.DELETE_BUTTON", "Delete")
    };
    let mut action = FormAction::new("delete", &title);
    action.icon = Some(if archive_files { "box" } else { "trash-bin" }.into());
    Some(rc(action))
}

/// AssetFormFactory::getFormActions()
pub fn get_form_actions<F: AssetFormFactory + ?Sized>(f: &F, cx: &Context) -> FieldList {
    let actions = FieldList::new(vec![]);
    if let Some(save) = f.get_save_action(cx) {
        actions.push(save);
    }
    if let Some(menu) = get_popover_menu(f, cx) {
        let count = menu.borrow().as_composite().map(|c| c.children.count()).unwrap_or(0);
        if count > 0 {
            actions.push(menu);
        }
    }
    actions
}

/// AssetFormFactory::getFormFields()
pub fn get_form_fields<F: AssetFormFactory + ?Sized>(f: &F, cx: &Context) -> FieldList {
    let title = cx.record.map(|r| r.obj.get_field("Title"));
    let mut header = HeaderField::new("TitleHeader", title, 1);
    header.dataless_field.form_field.add_extra_class("editor__heading");
    let mut group = FieldGroup::new(None, vec![rc(header)]);
    group.composite_field.form_field.name = "AssetEditorHeaderFieldGroup".into();
    let fields = FieldList::new(vec![rc(group), f.get_form_field_tabs(cx)]);
    if let Some(record) = cx.record {
        let mut preview = PreviewImageField::new("PreviewImage", &join_links(&[&cx.lam.class.link(""), "api/uploadFile"]));
        preview.record = Some(super::preview_record(cx, record));
        preview.form_field.add_extra_class("editor__file-preview");
        if cx.type_ != TYPE_ADMIN {
            preview.form_field.readonly = true;
        }
        fields.push(rc(HiddenField::new("ID", Some(PhpValue::Int(record.file.id)), PhpValue::Int(record.file.id))));
        fields.insert_after("AssetEditorHeaderFieldGroup", rc(preview), false);
    }
    f.update_form_fields(cx, &fields);
    fields
}

/// AssetFormFactory::getPopoverMenu()
pub fn get_popover_menu<F: AssetFormFactory + ?Sized>(f: &F, cx: &Context) -> Option<FieldRc> {
    let actions = f.get_popover_actions(cx);
    if actions.is_empty() {
        return None;
    }
    let mut popover = PopoverField::new(actions);
    let _ = popover.set_placement("top");
    popover.field_group.composite_field.form_field.name = "PopoverActions".into();
    popover.button_tooltip = Some(cx.t("SilverStripe\\AssetAdmin\\Forms\\FileFormFactory.OTHER_ACTIONS", "Other actions"));
    Some(rc(popover))
}

/// AssetFormFactory::getPopoverActions()
pub fn get_popover_actions(cx: &Context) -> Vec<FieldRc> {
    get_delete_action(cx).into_iter().collect()
}

/// AssetFormFactory::getFormFieldDetailsTab()
pub fn get_form_field_details_tab(cx: &Context) -> Tab {
    let mut location = TreeDropdownField::new(
        "ParentID",
        Some(PhpValue::Str(cx.t(&format!("{CLASS}.FOLDERLOCATION"), "Location"))),
        assets::FOLDER_CLASS,
        Rc::new(FolderTreeSource::new(cx.lam.st.clone(), cx.e())),
    );
    location.show_selected_path = true;
    let mut fields = vec![rc(TextField::new("Name", Some(PhpValue::Str(cx.t(&format!("{CLASS}.FILENAME"), "Filename"))), PhpValue::str(""), None))];
    location.set_empty_string(&cx.t(&format!("{CLASS}.ROOTNAME"), "(Top level)"));
    location.show_search = true;
    fields.push(rc(location));
    if !cx.record.is_some_and(AssetRecord::is_folder) {
        fields.push(rc(CheckboxField::new("ShowInSearch", Some(PhpValue::Str(cx.t(&format!("{CLASS}.SHOWINSEARRCH"), "Show in search?"))), PhpValue::Null)));
    }
    Tab::new("Details", None, fields)
}

/// AssetFormFactory::getFormFieldSecurityTab()
pub fn get_form_field_security_tab(cx: &Context) -> Tab {
    let option = |k: &str, v: &str, d: &str| (k.to_string(), PhpValue::Str(cx.t(&format!("{CLASS}.{v}"), d)));
    let viewers = vec![
        option("Inherit", "INHERIT", "Inherit from parent folder"),
        option("Anyone", "ANYONE", "Anyone"),
        option("LoggedInUsers", "LOGGED_IN", "Logged-in users"),
        option("OnlyTheseUsers", "ONLY_GROUPS", "Only these groups (choose from list)"),
        option("OnlyTheseMembers", "ONLY_MEMBERS", "Only these users (choose from list)"),
    ];
    let editors: Vec<(String, PhpValue)> = viewers.iter().filter(|(k, _)| k != "Anyone").cloned().collect();
    let assoc = |v: &[(String, PhpValue)]| PhpValue::assoc(v.iter().map(|(k, v)| (k.as_str(), v.clone())).collect());
    let id = cx.record.map(|r| r.file.id).unwrap_or(0);
    let members: Rc<dyn SearchableDropdownSource> = Rc::new(MemberSource(cx.lam.st.clone()));
    let groups = |name: &str, title_key: &str, default: &str, table: &'static str| {
        let source = Rc::new(GroupTreeSource::new(cx.lam.st.clone(), |st: &admin::admin_controller::AdminRequest| &st.store, &cx.e().i18n));
        let mut f = TreeMultiselectField::new(name, Some(PhpValue::Str(cx.t(&format!("{CLASS}.{title_key}"), default))), framework::security::group::CLASS, source);
        if cx.record.is_some() {
            // setValue($value, $record): the relation's IDs
            f.set_value(PhpValue::list(relation_ids(cx.store(), table, "GroupID", id).into_iter().map(PhpValue::Int).collect()));
        }
        f.save_relation = Some(set_by_id_list(table, "GroupID", "Group"));
        rc(f)
    };
    let member_field = |name: &str, title_key: &str, default: &str, table: &'static str| {
        let mut f = SearchableMultiDropdownField::new(
            &cx.e().i18n,
            name,
            Some(PhpValue::Str(cx.t(&format!("{CLASS}.{title_key}"), default))),
            Some(members.clone()),
            PhpValue::Null,
            "Title",
        );
        f.set_is_lazy_loaded(true);
        if cx.record.is_some() {
            f.set_value(PhpValue::list(relation_ids(cx.store(), table, "MemberID", id).into_iter().map(PhpValue::Int).collect()));
        }
        f.save_relation = Some(set_by_id_list(table, "MemberID", "Member"));
        rc(f)
    };
    Tab::new(
        "Permissions",
        None,
        vec![
            rc(OptionsetField::new("CanViewType", Some(PhpValue::Str(cx.t(&format!("{CLASS}.ACCESSHEADER"), "Who can view this file?"))), assoc(&viewers), PhpValue::Null)),
            groups("ViewerGroups", "VIEWERGROUPS", "Viewer Groups", "File_ViewerGroups"),
            member_field("ViewerMembers", "VIEWERMEMBERS", "Viewer Users", "File_ViewerMembers"),
            rc(OptionsetField::new("CanEditType", Some(PhpValue::Str(cx.t(&format!("{CLASS}.EDITHEADER"), "Who can edit this file?"))), assoc(&editors), PhpValue::Null)),
            groups("EditorGroups", "EDITORGROUPS", "Editor Groups", "File_EditorGroups"),
            member_field("EditorMembers", "EDITORMEMBERS", "Editor Users", "File_EditorMembers"),
        ],
    )
}

/// `Member::get()` as `(ID, Title)` in Member.default_sort (Surname, FirstName)
struct MemberSource(Rc<admin::admin_controller::AdminRequest>);

impl MemberSource {
    fn query(&self, ids: Option<&[i64]>) -> Vec<(i64, PhpValue)> {
        let mut sql = "SELECT \"ID\", \"FirstName\", \"Surname\" FROM \"Member\"".to_string();
        let mut params = vec![];
        if let Some(ids) = ids {
            sql.push_str(&format!(" WHERE \"ID\" IN ({})", vec!["?"; ids.len()].join(", ")));
            params = ids.iter().map(|i| PhpValue::Int(*i)).collect();
        }
        sql.push_str(" ORDER BY \"Surname\", \"FirstName\"");
        self.0
            .store
            .prepared(&sql, &params)
            .unwrap_or_default()
            .iter()
            .map(|r| {
                let get = |i: usize| r.get(i).map(|(_, v)| v.clone()).unwrap_or(PhpValue::Null);
                (get(0).to_int(), member_title(&get(1), &get(2)))
            })
            .collect()
    }
}

/// `Member::get()` (Member.default_sort: Surname, FirstName) with Member::getTitle() as the label
impl SearchableDropdownSource for MemberSource {
    fn items(&self, _label_field: &str) -> Vec<(i64, PhpValue)> {
        self.query(None)
    }
    fn by_ids(&self, ids: &[i64], _label_field: &str) -> Vec<(i64, PhpValue)> {
        self.query(Some(ids))
    }
}

/// Member::getTitle() (no title_format)
fn member_title(first: &PhpValue, surname: &PhpValue) -> PhpValue {
    match (first.truthy(), surname.truthy()) {
        (true, true) => PhpValue::Str(format!("{}, {}", surname.to_php_string(), first.to_php_string())),
        (_, true) => surname.clone(),
        (true, false) => first.clone(),
        _ => PhpValue::Null,
    }
}

/// the IDs of a many_many relation of the file (`File_ViewerMembers`.MemberID …)
fn relation_ids(store: &DataStore, table: &str, column: &str, id: i64) -> Vec<i64> {
    store
        .prepared(&format!("SELECT \"{column}\" FROM \"{table}\" WHERE \"FileID\" = ? ORDER BY \"ID\""), &[PhpValue::Int(id)])
        .unwrap_or_default()
        .iter()
        .filter_map(|r| r.first().map(|(_, v)| v.to_int()))
        .collect()
}

/// ManyManyList::setByIDList() of a many_many relation of the file (`File_ViewerGroups` …): the related records
/// not in the list are removed, the new IDs added in the list's order
fn set_by_id_list(table: &'static str, column: &'static str, child_table: &'static str) -> framework::forms::form_field::SaveRelation {
    Rc::new(move |store: &DataStore, record: &mut DataObject, ids: &[i64]| {
        let err = |e: String| framework::orm::data_object::OrmError::logic(e);
        let file_id = record.id();
        if file_id <= 0 {
            // an UnsavedRelationList: written with the record (only empty lists are submitted for a new folder)
            return if ids.is_empty() { Ok(()) } else { Err(err(format!("{table}: the relation of an unsaved record is not ported"))) };
        }
        // `$this->column('ID')`
        let has: Vec<i64> = store
            .prepared(
                &format!("SELECT \"{child_table}\".\"ID\" FROM \"{child_table}\" INNER JOIN \"{table}\" ON \"{table}\".\"{column}\" = \"{child_table}\".\"ID\" WHERE \"{table}\".\"FileID\" = ?"),
                &[PhpValue::Int(file_id)],
            )
            .map_err(err)?
            .iter()
            .filter_map(|r| r.first().map(|(_, v)| v.to_int()))
            .collect();
        // removeMany(array_diff($has, $idList))
        for id in has.iter().filter(|h| !ids.contains(h)) {
            store
                .prepared_exec(&format!("DELETE FROM \"{table}\" WHERE (\"{column}\" = ?) AND (\"FileID\" = ?)"), &[PhpValue::Int(*id), PhpValue::Int(file_id)])
                .map_err(err)?;
        }
        // add() of the new IDs (an existing join row is kept)
        for id in ids.iter().filter(|i| !has.contains(i)) {
            let exists = store
                .prepared(&format!("SELECT COUNT(*) FROM \"{table}\" WHERE \"{column}\" = ? AND \"FileID\" = ?"), &[PhpValue::Int(*id), PhpValue::Int(file_id)])
                .map_err(err)?
                .first()
                .and_then(|r| r.first().map(|(_, v)| v.to_int()))
                .unwrap_or(0);
            if exists == 0 {
                store
                    .prepared_exec(&format!("INSERT INTO \"{table}\" (\"FileID\", \"{column}\") VALUES (?, ?)"), &[PhpValue::Int(file_id), PhpValue::Int(*id)])
                    .map_err(err)?;
            }
        }
        Ok(())
    })
}

/// AssetFormFactory::buildFileStatusIcon()
pub fn build_file_status_icon(title: &str, font_class: &str) -> String {
    format!(
        "            <div class=\"file-status-icon\">\n                <span title=\"{title}\"\n                      aria-label=\"{title}\"\n                      class=\"icon file-status-icon__icon {font_class}\"\n                      data-bs-toggle=\"tooltip\"\n                      data-bs-placement=\"top\"\n                      data-bs-delay=\"150\"\n                      data-bs-animation=\"false\">\n                </span>\n            </div>"
    )
}

/// the UnsavedChangesIndicator of the file form actions
pub fn unsaved_changes_indicator() -> FieldRc {
    rc(UnsavedChangesIndicator::new())
}
