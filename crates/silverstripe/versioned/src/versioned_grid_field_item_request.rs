//! `SilverStripe\Versioned\VersionedGridFieldItemRequest`: the GridFieldDetailForm_ItemRequest of a versioned
//! (or recursively publishable) record – its publish / unpublish / archive buttons and actions.
//!
//! No GridField of this site lists a versioned model, so the item request is not wired into a controller:
//! the parts that differ from GridFieldDetailForm_ItemRequest are here for the caller that builds the form.

use framework::forms::composite_field;
use framework::forms::field_list::FieldList;
use framework::forms::form::Form;
use framework::forms::form_action::FormAction;
use framework::forms::form_field::{rc, FieldRc, FormFieldTrait};
use framework::forms::literal_field::LiteralField;
use framework::forms::tab::Tab;
use framework::forms::tab_set::TabSet;
use framework::orm::data_list::DataList;
use framework::orm::data_object::{DataObject, OrmError};
use framework::orm::{DataStore, Stage};
use framework::php_serialize::PhpValue;
use framework::view::dbfield::raw2xml;
use framework::view::Engine;

use crate::recursive_publishable;
use crate::versioned as v;

/// The PHP class name of VersionedGridFieldItemRequest.
pub const CLASS: &str = "SilverStripe\\Versioned\\VersionedGridFieldItemRequest";
const CMS_MAIN: &str = "SilverStripe\\CMS\\Controllers\\CMSMain";

/// The state of the record addVersionedButtons() reads
#[derive(Clone, Debug, Default)]
pub struct VersionedButtonsState {
    /// `isOnDraft()`.
    pub is_on_draft: bool,
    /// `isPublished()`.
    pub is_published: bool,
    /// `stagesDiffer()`.
    pub stages_differ: bool,
    /// `canPublish()`.
    pub can_publish: bool,
    /// `canUnpublish()`.
    pub can_unpublish: bool,
    /// `canEdit()`.
    pub can_edit: bool,
    /// `canDelete()`.
    pub can_delete: bool,
    /// `$liveRecord->findOwners(false)->count()` (None without a live record)
    pub live_owners: Option<usize>,
}

impl VersionedButtonsState {
    /// the record's state and permissions (canEdit() / canDelete() of the record's class)
    pub fn of(ds: &DataStore, record: &DataObject) -> Result<VersionedButtonsState, OrmError> {
        let methods = crate::permissions::of(record.class());
        let can_delete = match v::can_delete(ds, record)? {
            Some(vote) => vote,
            None => methods.can_delete(ds, record),
        };
        let live_record = v::get_by_stage(record.class(), Stage::Live).by_id(ds, record.id())?;
        let live_owners = match &live_record {
            Some(l) => Some(recursive_publishable::find_owners(ds, l, Stage::Live, false)?.len()),
            None => None,
        };
        Ok(VersionedButtonsState {
            is_on_draft: v::is_on_draft(ds, record)?,
            is_published: v::is_published(ds, record)?,
            stages_differ: v::stages_differ(ds, record)?,
            can_publish: v::can_publish(ds, record),
            can_unpublish: v::can_unpublish(ds, record),
            can_edit: methods.can_edit(ds, record),
            can_delete,
            live_owners,
        })
    }
}

/// Which buttons getFormActions() adds before the updateFormActions extensions
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ButtonsKind {
    /// a staged versioned record: addVersionedButtons()
    Versioned,
    /// an unstaged record that owns other records: addUnversionedButtons()
    Unversioned,
    /// No buttons of its own.
    None,
}

/// getFormActions(): the buttons of the record
pub fn buttons_kind(record: Option<&DataObject>, owns: &[String]) -> ButtonsKind {
    let Some(record) = record else { return ButtonsKind::None };
    let owner_is_staged = v::versioned_of(record.class()).is_some_and(|x| x.has_stages());
    if owner_is_staged {
        ButtonsKind::Versioned
    } else if !owns.is_empty() {
        // every DataObject is RecursivePublishable
        ButtonsKind::Unversioned
    } else {
        ButtonsKind::None
    }
}

fn form_action(field: &FieldRc, f: impl FnOnce(&mut FormAction)) {
    if let Some(a) = field.borrow_mut().downcast_mut::<FormAction>() {
        f(a);
    }
}

/// addVersionedButtons(): Saved / Publish / Unpublish / Archive and the "More options" menu with the record
/// information (`information`: the record's `_Information` template rendered with Live and ExistsOnLive)
pub fn add_versioned_buttons(e: &Engine, state: &VersionedButtonsState, information: &str, actions: &FieldList) {
    let t = |k: &str, d: &str| e.translate(&format!("{CLASS}.{k}"), d);
    // "save", supports an alternate state that is still clickable, but notifies the user that the action is not needed.
    let no_changes_classes = "btn-outline-primary";
    let major_actions = actions.field_by_name("MajorActions");

    // "more options" action
    let mut more_options = Tab::new("MoreOptions", Some(&t("MoreOptions", "More options")), vec![]);
    more_options.icon = "dot-3".into();
    more_options.base_mut().add_extra_class("popover-actions-simulate popover-actions-simulate--no-icon btn--icon-xl");
    let more_options = rc(more_options);
    let mut root_tab_set = TabSet::new("ActionMenus", None, vec![]);
    root_tab_set.base_mut().add_extra_class("ss-ui-action-tabset action-menus noborder");
    let root_tab_set = rc(root_tab_set);
    composite_field::push(&root_tab_set, more_options.clone());
    composite_field::push(&more_options, rc(LiteralField::new("Information", information)));

    // "save" action
    let action_save = major_actions.as_ref().and_then(|m| {
        let children = m.borrow().as_composite().map(|c| c.children.clone())?;
        children.field_by_name("action_doSave")
    });
    if state.can_edit && state.is_on_draft {
        if let Some(save) = &action_save {
            form_action(save, |a| {
                a.set_title(PhpValue::Str(t("BUTTONSAVED", "Saved")));
                a.icon = Some("tick".into());
                a.base_mut().set_attribute("data-icon-alternate", "save");
                a.base_mut().remove_extra_class("btn-primary");
                a.base_mut().add_extra_class("btn-outline-primary");
                a.base_mut().set_attribute("data-btn-alternate-add", "btn-primary");
                a.base_mut().set_attribute("data-btn-alternate-remove", "btn-outline-primary");
                a.base_mut().set_attribute("data-text-alternate", e.translate(&format!("{CMS_MAIN}.SAVEDRAFT"), "Save draft"));
            });
        }
    }

    // "publish" action
    if state.can_publish && state.is_on_draft {
        // "publish", as with "save", it supports an alternate state to show when action is needed.
        let mut publish = FormAction::new("doPublish", &t("BUTTONPUBLISHED", "Published"));
        publish.icon = Some("tick".into());
        publish.base_mut().set_attribute("data-icon-alternate", "rocket");
        publish.base_mut().add_extra_class(no_changes_classes);
        publish.base_mut().set_attribute("data-btn-alternate-add", "btn-primary");
        publish.base_mut().set_attribute("data-btn-alternate-remove", no_changes_classes);
        publish.use_button_tag = true;
        publish.base_mut().set_attribute("data-text-alternate", t("BUTTONSAVEPUBLISH", "Publish"));
        // Set up the initial state of the button to reflect the state of the underlying record object.
        if state.stages_differ {
            publish.icon = Some("rocket".into());
            publish.base_mut().add_extra_class("btn-primary");
            publish.set_title(PhpValue::Str(t("BUTTONSAVEPUBLISH", "Publish")));
            publish.base_mut().remove_extra_class(no_changes_classes);
        }
        actions.insert_after("action_doSave", rc(publish), true);
    }

    // "unpublish" action
    if state.is_published && state.is_on_draft && state.can_unpublish {
        let mut unpublish = FormAction::new("doUnpublish", &t("BUTTONUNPUBLISH", "Unpublish"));
        unpublish.base_mut().description = Some(t("BUTTONUNPUBLISHDESC", "Remove this record from the published site"));
        unpublish.base_mut().add_extra_class("btn-secondary");
        if let Some(owners) = state.live_owners {
            unpublish.base_mut().set_attribute("data-owners", PhpValue::Int(owners as i64));
        }
        composite_field::push(&more_options, rc(unpublish));
    }

    // "archive" action
    if (state.is_on_draft || state.is_published) && state.can_delete {
        // Replace "delete" action
        actions.remove_by_name("action_doDelete", false);
        let title = if state.is_published {
            e.translate(&format!("{CMS_MAIN}.UNPUBLISH_AND_ARCHIVE"), "Unpublish and archive")
        } else {
            e.translate(&format!("{CMS_MAIN}.ARCHIVE"), "Archive")
        };
        let mut archive = FormAction::new("doArchive", &title);
        archive.base_mut().add_extra_class("delete btn btn-secondary");
        archive.base_mut().description = Some(t("BUTTONARCHIVEDESC", "Unpublish and send to archive"));
        composite_field::push(&more_options, rc(archive));
    }

    actions.insert_after("MajorActions", root_tab_set, true);
}

/// the afterExtending('updateItemEditForm') callback: remove ActionMenus when ActionMenus.MoreOptions has
/// nothing but Tab / TabSet fields
pub fn remove_empty_action_menus(form: &Form) {
    let actions = form.actions();
    let Ok(Some(more_options)) = actions.find_tab("ActionMenus.MoreOptions") else { return };
    let children = more_options.borrow().as_composite().map(|c| c.children.clone());
    let Some(children) = children else { return };
    // Check if there are any fields other than structural Tab/TabSet fields
    let mut has_content = false;
    children.recursive_walk(&mut |f: &FieldRc| {
        let b = f.borrow();
        if !b.is_a("SilverStripe\\Forms\\Tab") && !b.is_a("SilverStripe\\Forms\\TabSet") {
            has_content = true;
        }
    });
    if !has_content {
        actions.remove_by_name("ActionMenus", false);
    }
}

/// addUnversionedButtons(): "Apply changes" for a saved record the member can edit
pub fn add_unversioned_buttons(e: &Engine, can_edit: bool, record_id: i64, actions: &FieldList) {
    if !can_edit {
        return;
    }
    let Some(save) = actions.field_by_name("action_doSave") else { return };
    if record_id == 0 {
        return;
    }
    form_action(&save, |a| {
        a.set_title(PhpValue::Str(e.translate(&format!("{CLASS}.BUTTONAPPLYCHANGES"), "Apply changes")));
        a.icon = Some("save".into());
        a.base_mut().add_extra_class("btn-primary");
    });
}

/// saveFormIntoRecord(): an unversioned record that is publishable is published right away
pub fn after_save_form_into_record(ds: &DataStore, record: &mut DataObject, i18n: &framework::view::i18n::Translator) -> Result<(), OrmError> {
    // Note: Don't publish if versioned, since that's a separate action
    if v::versioned_of(record.class()).is_none() {
        recursive_publishable::publish_recursive(ds, record, i18n)?;
    }
    Ok(())
}

/// The result of an action: the form message (HTML) and the X-Status header (rawurlencode()d by the caller)
#[derive(Clone, Debug, PartialEq)]
pub struct ActionMessage {
    /// The form message (HTML).
    pub form_message: String,
    /// The `X-Status` header.
    pub x_status: String,
}

/// doArchive(): archive the record (403 without canDelete()); the caller redirects back to the list with
/// `X-Pjax: Content`
pub fn do_archive(ds: &DataStore, e: &Engine, record: &mut DataObject, can_delete: bool, singular_name: &str) -> Result<ActionMessage, (u16, String)> {
    if !can_delete {
        return Err((403, String::new()));
    }
    // Record name before it's deleted
    let title = record.get_str("Title");
    v::do_archive(ds, record).map_err(|e| (500, e.message))?;
    let message = e.i18n.t(&format!("{CLASS}.Archived"), "Archived {name} \"{title}\"", &[("name", raw2xml(singular_name)), ("title", raw2xml(&title))]);
    Ok(ActionMessage { form_message: message.clone(), x_status: message })
}

/// doPublish(): publish the saved record recursively (403 without canPublish()); `edit_url` is
/// `$this->Link('edit')` of the saved record; the caller redirects with redirectAfterSave()
pub fn do_publish(
    ds: &DataStore,
    e: &Engine,
    record: &mut DataObject,
    singular_name: &str,
    edit_url: &str,
) -> Result<ActionMessage, (u16, String)> {
    if !v::can_publish(ds, record) {
        return Err((403, String::new()));
    }
    recursive_publishable::publish_recursive(ds, record, &e.i18n).map_err(|e| (500, e.message))?;
    let title = record.get_str("Title");
    let link = format!("<a href=\"{edit_url}\">{}</a>", raw2xml(&title));
    let form_message = e.i18n.t(&format!("{CLASS}.Published"), "Published {name} {link}", &[("name", raw2xml(singular_name)), ("link", link)]);
    let x_status = e.i18n.t(
        &format!("{CLASS}.PUBLISHEDTOASTMESSAGE"),
        "Published {type} \"{title}\"",
        &[("type", singular_name.to_string()), ("title", title)],
    );
    Ok(ActionMessage { form_message, x_status })
}

/// doUnpublish(): unpublish the record (403 without canUnpublish()); the caller redirects back to the edit form
pub fn do_unpublish(ds: &DataStore, e: &Engine, record: &mut DataObject, singular_name: &str) -> Result<ActionMessage, (u16, String)> {
    if !v::can_unpublish(ds, record) {
        return Err((403, String::new()));
    }
    // Record name before it's deleted
    let title = record.get_str("Title");
    v::do_unpublish(ds, record).map_err(|e| (500, e.message))?;
    let message = e.i18n.t(&format!("{CLASS}.Unpublished"), "Unpublished {name} \"{title}\"", &[("name", raw2xml(singular_name)), ("title", raw2xml(&title))]);
    Ok(ActionMessage { form_message: message.clone(), x_status: message })
}

/// `Versioned::get_by_stage(get_class($record), Versioned::LIVE)->byID($record->ID)`
pub fn live_record(ds: &DataStore, record: &DataObject) -> Result<Option<DataObject>, OrmError> {
    DataList::create(record.class()).in_stage(Stage::Live).by_id(ds, record.id())
}
