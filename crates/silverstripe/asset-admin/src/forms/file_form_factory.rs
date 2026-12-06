//! `SilverStripe\AssetAdmin\Forms\FileFormFactory` – the edit form of a file (admin type): title, specs,
//! Details / Permissions / Used on tabs, save / publish and the "Other actions" popover.

use std::rc::Rc;

use admin::forms::used_on_table::UsedOnTable;
use framework::forms::datetime_field::DatetimeField;
use framework::forms::field_group::FieldGroup;
use framework::forms::field_list::FieldList;
use framework::forms::form_action::FormAction;
use framework::forms::form_field::{rc, FieldRc};
use framework::forms::hidden_field::HiddenField;
use framework::forms::literal_field::LiteralField;
use framework::forms::tab::Tab;
use framework::forms::tab_set::TabSet;
use framework::forms::text_field::TextField;
use framework::php_serialize::PhpValue;

use framework::forms::checkbox_field::CheckboxField;
use framework::forms::header_field::HeaderField;

use super::asset_form_factory::{self as base, AssetFormFactory, AssetRecord, Context, TYPE_ADMIN, TYPE_INSERT_LINK, TYPE_INSERT_MEDIA, TYPE_SELECT};

/// The PHP class name of FileFormFactory.
pub const CLASS: &str = "SilverStripe\\AssetAdmin\\Forms\\FileFormFactory";
const ASSET_ADMIN: &str = "SilverStripe\\AssetAdmin\\Controller\\AssetAdmin";

/// `private static $show_history`
pub const SHOW_HISTORY: bool = false;

/// `FileFormFactory`.
pub struct FileFormFactory {
    /// getSpecsMarkup() (ImageFormFactory overrides it)
    pub specs_markup: fn(&Context, &AssetRecord) -> Option<String>,
    /// getFormFieldAttributesTab() (ImageFormFactory overrides it)
    pub attributes_tab: fn(&Context) -> Tab,
}

impl Default for FileFormFactory {
    fn default() -> Self {
        FileFormFactory { specs_markup: get_specs_markup, attributes_tab: get_form_field_attributes_tab }
    }
}

/// `$record->appCategory() !== 'image'`
fn is_not_image_category(cx: &Context) -> bool {
    cx.record.and_then(|r| r.file.app_category()) != Some("image")
}

impl AssetFormFactory for FileFormFactory {
    /// FileFormFactory::getFormFieldTabs()
    fn get_form_field_tabs(&self, cx: &Context) -> FieldRc {
        let mut type_ = cx.type_;
        // Unsupported media insertion will use insert link form instead
        if type_ == TYPE_INSERT_MEDIA && is_not_image_category(cx) {
            type_ = TYPE_INSERT_LINK;
        }
        let tabs = match type_ {
            TYPE_INSERT_MEDIA => vec![rc((self.attributes_tab)(cx))],
            TYPE_INSERT_LINK => vec![rc(get_form_field_link_options_tab(cx))],
            _ => {
                let mut tabs = vec![rc(self.get_form_field_details_tab(cx)), rc(base::get_form_field_security_tab(cx)), rc(get_form_field_usage_tab(cx))];
                if SHOW_HISTORY {
                    if let Some(record) = cx.record {
                        tabs.push(rc(get_form_field_history_tab(cx, record)));
                    }
                }
                tabs
            }
        };
        let tabs = rc(TabSet::new("Editor", None, tabs));
        if type_ == TYPE_SELECT {
            tabs.borrow_mut().as_dyn_mut().set_readonly(true);
        }
        tabs
    }

    /// FileFormFactory::getValidator(): `Text` is required with RequireLinkText
    fn get_validator_fields(&self, cx: &Context) -> Vec<&'static str> {
        if cx.require_link_text {
            vec!["Name", "Text"]
        } else {
            vec!["Name"]
        }
    }

    /// FileFormFactory::getFormFieldDetailsTab()
    fn get_form_field_details_tab(&self, cx: &Context) -> Tab {
        let tab = base::get_form_field_details_tab(cx);
        let title = cx.t("SilverStripe\\Assets\\File.db_Title", "Title");
        let created = rc(DatetimeField::new("Created", Some(PhpValue::Str(cx.t(&format!("{ASSET_ADMIN}.CREATED"), "First uploaded"))), PhpValue::Null));
        created.borrow_mut().set_readonly(true);
        let last_edited = rc(DatetimeField::new("LastEdited", Some(PhpValue::Str(cx.t(&format!("{ASSET_ADMIN}.LASTEDIT"), "Last changed"))), PhpValue::Null));
        last_edited.borrow_mut().set_readonly(true);
        let children = &tab.composite_field.children;
        children.insert_before("Name", rc(TextField::new("Title", Some(PhpValue::Str(title)), PhpValue::Null, None)), false);
        children.push(created);
        children.push(last_edited);
        tab
    }

    /// FileFormFactory::getFormFields(): the `updateFormFields` callback
    fn update_form_fields(&self, cx: &Context, fields: &FieldList) {
        if cx.type_ == TYPE_INSERT_MEDIA && is_not_image_category(cx) {
            let msg = cx.t(
                &format!("{CLASS}.UNEMEDABLE_MESSAGE"),
                "<p class=\"alert alert-info alert--no-border editor__top-message\">This file type can only be inserted as a link. You can edit the link once it is inserted.</p>",
            );
            fields.unshift(rc(LiteralField::new("UnembedableMessage", &msg)));
        }
        let specs = cx.record.and_then(|r| (self.specs_markup)(cx, r));
        fields.insert_after("TitleHeader", rc(specs.as_deref().map_or_else(|| LiteralField::new_null("FileSpecs"), |s| LiteralField::new("FileSpecs", s))), false);
        fields.push(rc(HiddenField::new("FileFilename", None, PhpValue::Null)));
        fields.push(rc(HiddenField::new("FileHash", None, PhpValue::Null)));
        fields.push(rc(HiddenField::new("FileVariant", None, PhpValue::Null)));
    }

    /// FileFormFactory::getFormActions()
    fn get_form_actions(&self, cx: &Context) -> FieldList {
        let mut items: Vec<FieldRc> = if cx.type_ == TYPE_INSERT_MEDIA || cx.type_ == TYPE_SELECT {
            get_insert_action(cx)
                .map(|a| {
                    let label = if cx.file_selected { cx.t("AssetAdmin.UPDATE_FILE", "Update file") } else { cx.t("AssetAdmin.INSERT_FILE", "Insert file") };
                    a.borrow_mut().set_title(PhpValue::Str(label));
                    a
                })
                .into_iter()
                .collect()
        } else if cx.type_ == TYPE_INSERT_LINK {
            get_insert_link_action(cx).into_iter().collect()
        } else {
            [base::get_save_action(cx), get_publish_action(cx)].into_iter().flatten().collect()
        };
        if items.len() > 1 {
            let mut group = FieldGroup::new(None, items);
            group.composite_field.form_field.name = "Actions".into();
            group.composite_field.form_field.add_extra_class("btn-group");
            items = vec![rc(group)];
        }
        if cx.type_ == TYPE_ADMIN {
            if let Some(popover) = base::get_popover_menu(self, cx) {
                items.push(popover);
            }
        }
        items.push(base::unsaved_changes_indicator());
        FieldList::new(items)
    }

    /// FileFormFactory::getPopoverActions(): edit image, replace, download and unpublish before delete
    fn get_popover_actions(&self, cx: &Context) -> Vec<FieldRc> {
        let mut actions: Vec<Option<FieldRc>> =
            vec![get_edit_image_action(cx), get_replace_file_action(cx), get_download_file_action(cx), get_unpublish_action(cx)];
        actions.push(base::get_delete_action(cx));
        actions.into_iter().flatten().collect()
    }
}

/// FileFormFactory::getFormFieldLinkOptionsTab()
fn get_form_field_link_options_tab(cx: &Context) -> Tab {
    let tab = Tab::new(
        "LinkOptions",
        Some(&cx.t(&format!("{CLASS}.LINKOPTIONS"), "Link options")),
        vec![
            rc(TextField::new("Description", Some(PhpValue::Str(cx.t(&format!("{CLASS}.LINKDESCR"), "Link description"))), PhpValue::str(""), None)),
            rc(CheckboxField::new("TargetBlank", Some(PhpValue::Str(cx.t(&format!("{CLASS}.LINKOPENNEWWIN"), "Open in new window/tab"))), PhpValue::Null)),
        ],
    );
    if cx.require_link_text {
        let text = rc(TextField::new("Text", Some(PhpValue::Str(cx.t(&format!("{CLASS}.LINKTEXT"), "Link text"))), PhpValue::str(""), None));
        tab.composite_field.children.insert_before("Description", text, false);
    }
    tab
}

/// FileFormFactory::getFormFieldAttributesTab()
pub fn get_form_field_attributes_tab(cx: &Context) -> Tab {
    let description = cx.t(&format!("{ASSET_ADMIN}.AttributesDescription"), "These changes will only affect this particular placement of the file.");
    Tab::new(
        "Placement",
        None,
        vec![
            rc(HeaderField::new(&cx.t(&format!("{ASSET_ADMIN}.Placement"), "Placement"), None, 2)),
            rc(LiteralField::new("AttributesDescription", &format!("<p>{description}</p>"))),
            rc(TextField::new("Caption", Some(PhpValue::Str(cx.t(&format!("{ASSET_ADMIN}.Caption"), "Caption"))), PhpValue::str(""), None)),
        ],
    )
}

/// FileFormFactory::getInsertAction()
fn get_insert_action(cx: &Context) -> Option<FieldRc> {
    let record = cx.record?;
    if record.file.id <= 0 || !record.file.can_view(cx.store()) {
        return None;
    }
    let mut action = FormAction::new("insert", "Insert");
    action.icon = Some("plus-circled".into());
    let action = rc(action);
    action.borrow_mut().as_dyn_mut().set_schema_data(&PhpValue::assoc(vec![("data", PhpValue::assoc(vec![("buttonStyle", PhpValue::str("primary"))]))]));
    Some(action)
}

/// FileFormFactory::getInsertLinkAction()
fn get_insert_link_action(cx: &Context) -> Option<FieldRc> {
    let record = cx.record?;
    if record.file.id <= 0 || !record.file.can_view(cx.store()) {
        return None;
    }
    let action = rc(FormAction::new("insert", &cx.t(&format!("{CLASS}.INSERT_LINK"), "Link to file")));
    action.borrow_mut().as_dyn_mut().set_schema_data(&PhpValue::assoc(vec![("data", PhpValue::assoc(vec![("buttonStyle", PhpValue::str("primary"))]))]));
    Some(action)
}

/// FileFormFactory::getFormFieldUsageTab()
/// FileFormFactory::getFormFieldHistoryTab()
fn get_form_field_history_tab(cx: &Context, record: &super::asset_form_factory::AssetRecord) -> Tab {
    let field = super::history_list_field::HistoryListField::new("HistoryList").set_record(cx.store(), assets::FILE_CLASS, record.file.id);
    Tab::new("History", None, vec![rc(field)])
}

fn get_form_field_usage_tab(cx: &Context) -> Tab {
    let mut used_on = UsedOnTable::new("UsedOnTable");
    used_on.record = cx.record.map(|r| (r.file.id, r.class().to_string()));
    Tab::new("Usage", Some(&cx.t(&format!("{CLASS}.USAGE"), "Used on")), vec![rc(used_on)])
}

/// FileFormFactory::getPublishAction()
fn get_publish_action(cx: &Context) -> Option<FieldRc> {
    let record = cx.record?;
    let store = cx.store();
    // Versioned::canPublish(): canEdit()
    if !record.file.can_edit(store) {
        return None;
    }
    let mut action = FormAction::new("publish", &cx.t(&format!("{ASSET_ADMIN}.PUBLISH_BUTTON"), "Publish"));
    action.icon = Some("rocket".into());
    let action = rc(action);
    action.borrow_mut().as_dyn_mut().set_schema_state(&PhpValue::assoc(vec![(
        "data",
        PhpValue::assoc(vec![
            ("isPublished", PhpValue::Bool(record.file.is_published(store))),
            ("isModified", PhpValue::Bool(record.file.is_modified_on_draft(store))),
            ("pristineTitle", PhpValue::Str(cx.t(&format!("{CLASS}.PUBLISHED"), "Published"))),
            ("pristineIcon", PhpValue::str("tick")),
            ("dirtyTitle", PhpValue::Str(cx.t(&format!("{CLASS}.PUBLISH"), "Publish"))),
            ("dirtyIcon", PhpValue::str("rocket")),
            ("pristineClass", PhpValue::str("btn-outline-primary")),
            ("dirtyClass", PhpValue::str("btn-primary")),
        ]),
    )]));
    Some(action)
}

/// FileFormFactory::getSpecsMarkup()
pub fn get_specs_markup(cx: &Context, record: &AssetRecord) -> Option<String> {
    if !record.file.exists_record(&cx.store().base_path) {
        return None;
    }
    let size = record.file.size(&cx.store().base_path).unwrap_or_default();
    Some(format!("<div class=\"editor__specs\">{} {}</div>", size, get_status_flag_markup(cx, record)))
}

/// FileFormFactory::getStatusFlagMarkup() (no extension tracks form uploads)
pub fn get_status_flag_markup(cx: &Context, record: &AssetRecord) -> String {
    let store = cx.store();
    let mut html = String::new();
    if record.file.has_restricted_access(store) {
        let title = cx.t("SilverStripe\\Admin\\FileStatusIcon.ACCESS_RESTRICTED", "Restricted access");
        html.push_str(&base::build_file_status_icon(&title, "font-icon-user-lock"));
    }
    // File::getStatusTitle()
    let status = if record.file.is_on_draft_only(store) {
        cx.t("SilverStripe\\Assets\\File.DRAFT", "Draft")
    } else if record.file.is_modified_on_draft(store) {
        cx.t("SilverStripe\\Assets\\File.MODIFIED", "Modified")
    } else {
        String::new()
    };
    if !status.is_empty() {
        html.push_str(&format!("<span class=\"editor__status-flag\">{status}</span>"));
    }
    html
}

/// FileFormFactory::getUnpublishAction(): the live owners are the FileLink records of the file
fn get_unpublish_action(cx: &Context) -> Option<FieldRc> {
    let record = cx.record?;
    let store = cx.store();
    if record.file.id <= 0 || !record.file.is_published(store) || !record.file.can_edit(store) {
        return None;
    }
    let owners = store
        .prepared("SELECT COUNT(DISTINCT \"ID\") FROM \"FileLink\" WHERE \"LinkedID\" = ?", &[PhpValue::Int(record.file.id)])
        .ok()
        .and_then(|r| r.first().and_then(|r| r.first().map(|(_, v)| v.to_int())))
        .unwrap_or(0);
    let mut action = FormAction::new("unpublish", &cx.t(&format!("{ASSET_ADMIN}.UNPUBLISH_BUTTON"), "Unpublish"));
    action.icon = Some("cancel-circled".into());
    let action = rc(action);
    action.borrow_mut().as_dyn_mut().set_schema_data(&PhpValue::assoc(vec![("data", PhpValue::assoc(vec![("owners", PhpValue::Int(owners))]))]));
    Some(action)
}

/// FileFormFactory::getReplaceFileAction()
fn get_replace_file_action(cx: &Context) -> Option<FieldRc> {
    let record = cx.record?;
    if record.file.id <= 0 || !record.file.can_edit(cx.store()) {
        return None;
    }
    let mut action = FormAction::new("replacefile", &cx.t(&format!("{CLASS}.REPLACE_FILE"), "Replace file"));
    action.icon = Some("upload".into());
    Some(rc(action))
}

/// FileFormFactory::getEditImageAction(): images the member can edit, with create rights in the folder
fn get_edit_image_action(cx: &Context) -> Option<FieldRc> {
    let record = cx.record?;
    let store = cx.store();
    if record.file.id <= 0 || !record.is_image() || !record.file.can_edit(store) {
        return None;
    }
    // Image::canCreate($member, ['Parent' => $folder])
    let can_create = store.viewer.as_deref().is_some_and(|m| m.check(&[assets::EDIT_ALL]))
        || (record.file.parent_id > 0 && assets::File::by_id_in(store, store.stage, record.file.parent_id).is_some_and(|p| p.can_edit(store)));
    if !can_create {
        return None;
    }
    let mut action = FormAction::new("editimage", &cx.t(&format!("{CLASS}.EDIT_IMAGE"), "Edit image"));
    action.icon = Some("edit".into());
    Some(rc(action))
}

/// FileFormFactory::getDownloadFileAction()
fn get_download_file_action(cx: &Context) -> Option<FieldRc> {
    let record = cx.record?;
    if record.file.id <= 0 || !record.file.can_edit(cx.store()) {
        return None;
    }
    let mut action = FormAction::new("downloadfile", &cx.t(&format!("{CLASS}.DOWNLOAD_FILE"), "Download file"));
    action.icon = Some("down-circled".into());
    Some(rc(action))
}

#[allow(unused)]
fn _unused(_: Rc<()>) {}
