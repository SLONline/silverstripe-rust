//! GridFieldDetailForm_ItemRequest (framework/src/Forms/GridField/GridFieldDetailForm_ItemRequest.php) – the
//! `item/<ID>` request of a GridFieldDetailForm: the record's ItemEditForm in view() and edit().
//!
//! doSave() / doDelete() write the record's DataObject. Not ported yet: the conversion to another ClassName,
//! `$list->add()` of a has_many list and getLostRecordRedirection().

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use super::grid_field::GridField;
use super::grid_field_detail_form::{self, GridFieldDetailForm};
use super::grid_state::GridStateData;
use crate::array_data::ArrayData;
use crate::control::join_links;
use crate::forms::composite_field::CompositeField;
use crate::forms::field_list::FieldList;
use crate::forms::form::{Form, SecurityToken};
use crate::forms::form_action::FormAction;
use crate::forms::form_field::{rc, FieldRc, FormFieldTrait};
use crate::forms::hidden_field::HiddenField;
use crate::forms::literal_field::LiteralField;
use crate::forms::validation::composite_validator::CompositeValidator;
use crate::forms::validation::validator::Validator;
use crate::json::Json;
use crate::control::session::Session;
use crate::forms::validation::ValidationResult;
use crate::orm::data_object::{DataObject, OrmError};
use crate::orm::DataStore;
use crate::php_serialize::PhpValue;
use crate::security::Member;
use crate::view::html::HTML;
use crate::view::render::Renderer;
use crate::view::value::{Value, ViewData};
use crate::view::Engine;

/// PHP class name (`SilverStripe\Forms\GridField\GridFieldDetailForm_ItemRequest`).
pub const CLASS: &str = "SilverStripe\\Forms\\GridField\\GridFieldDetailForm_ItemRequest";

/// An `onAfterSave` extension hook of the ItemRequest (RecursivePublishableHandler: publishRecursive())
pub type OnAfterSave = fn(&DataStore, &mut DataObject, &crate::view::i18n::Translator) -> Result<(), OrmError>;

static ON_AFTER_SAVE: std::sync::RwLock<Vec<OnAfterSave>> = std::sync::RwLock::new(Vec::new());

/// GridFieldDetailForm_ItemRequest.extensions: register an `onAfterSave` hook
pub fn register_on_after_save(hook: OnAfterSave) {
    if let Ok(mut hooks) = ON_AFTER_SAVE.write() {
        hooks.push(hook);
    }
}

/// `$this->extend('onAfterSave', $record)` with the registered hooks (also LeftAndMain::save(), which has the
/// same RecursivePublishableHandler extension)
pub fn on_after_save(ds: &DataStore, record: &mut DataObject, i18n: &crate::view::i18n::Translator) -> Result<(), OrmError> {
    let hooks: Vec<OnAfterSave> = ON_AFTER_SAVE.read().map(|h| h.clone()).unwrap_or_default();
    for hook in hooks {
        hook(ds, record, i18n)?;
    }
    Ok(())
}

/// The record of an item request (the DataObject methods the ItemRequest calls)
pub trait DetailRecord {
    /// The record's `ID` (0 for a new record).
    fn id(&self) -> i64;
    /// `$record->ClassName`
    fn class_name(&self) -> &'static str;
    /// the record loaded again with the item request's list (`item/<ID>` after a save)
    fn load_by_id(&self, ds: &DataStore, id: i64) -> Option<Rc<dyn DetailRecord>>;
    /// the record after doSave(): `$this->record` keeps the values the form saved into it (`obj`), the list's
    /// record has the written ones
    fn saved(&self, ds: &DataStore, obj: &DataObject) -> Option<Rc<dyn DetailRecord>> {
        self.load_by_id(ds, obj.id())
    }
    /// the record's DataObject: DataObject::get_by_id(), `Class::create()` for a new record
    fn data_object(&self, ds: &DataStore) -> Result<Option<DataObject>, OrmError> {
        if self.id() == 0 {
            Ok(Some(DataObject::create(ds, self.class_name())))
        } else {
            DataObject::get_by_id(ds, self.class_name(), self.id())
        }
    }
    /// `$record->Title`
    fn title(&self) -> Option<String>;
    /// `$record->Title` after delete() (the ID is 0)
    fn deleted_title(&self) -> Option<String> {
        self.title()
    }
    /// `$record->canView($member)`.
    fn can_view(&self, member: Option<&Member>) -> bool;
    /// `$record->canEdit($member)`.
    fn can_edit(&self, member: Option<&Member>) -> bool;
    /// `$record->canDelete($member)`.
    fn can_delete(&self, member: Option<&Member>) -> bool;
    /// `$record->canCreate($member)`.
    fn can_create(&self, member: Option<&Member>) -> bool;
    /// getCMSFields() with the record's values loaded (Form::loadDataFrom())
    fn cms_fields(&self, e: &Engine, ds: &DataStore, current: Option<&Member>) -> FieldList;
    /// DataObject::getRequireSudoMode()
    fn require_sudo_mode(&self) -> bool;
    /// DataObject::i18n_singular_name()
    fn singular_name(&self, e: &Engine) -> String;
    /// getCMSCompositeValidator(): the validator of the item edit form (GridFieldDetailForm has none set)
    fn cms_composite_validator(&self, _ds: &DataStore) -> Box<dyn Validator> {
        Box::new(CompositeValidator::new(vec![]))
    }
    /// getStatusFlagMarkup()
    fn status_flag_markup(&self, _css_class: &str) -> String {
        String::new()
    }
}

/// What the ItemRequest takes from its controllers (the popup controller and the toplevel controller)
pub struct ItemRequestContext {
    /// `$this->popupController->Breadcrumbs(false)`: (Title, Link) – None when the controller has no
    /// Breadcrumbs()
    pub parent_breadcrumbs: Option<Vec<(String, Option<String>)>>,
    /// `$controller->Link()` of the toplevel controller
    pub toplevel_link: String,
    /// the toplevel controller is an AdminController
    pub is_admin_controller: bool,
    /// the form's SecurityToken (None = disabled)
    pub security_token: Option<SecurityToken>,
    /// SudoModeServiceInterface::check()
    pub sudo_mode_active: bool,
    /// `Security::getCurrentUser()`.
    pub current_member: Option<Rc<Member>>,
    /// `updateFormActions` extension hooks
    pub update_form_actions: Vec<fn(&FieldList)>,
    /// Form::restoreFormState(): the validation result of the form's session state (`FormInfo.<FormName>.result`)
    pub restore_result: RefCell<Option<ValidationResult>>,
    /// the GridField's list is a many_many relation of a record: (class, ID, relation) – None: a DataList
    pub list_relation: Option<(&'static str, i64, String)>,
}

/// the session key of the ItemEditForm's validation result (Form::getSessionKey() of `Form_ItemEditForm`)
pub const ITEM_EDIT_FORM_SESSION_RESULT: &str = "FormInfo.Form_ItemEditForm.result";
/// the session key of the ItemEditForm's data
pub const ITEM_EDIT_FORM_SESSION_DATA: &str = "FormInfo.Form_ItemEditForm.data";

/// What an action of the ItemEditForm (doSave(), doDelete()) leaves to the toplevel controller
pub struct ActionResult {
    /// The response for the toplevel controller.
    pub response: ItemResponse,
    /// the X-Status header of the controller response
    pub x_status: Option<String>,
}

/// An error of an ItemEditForm action
pub enum ActionError {
    /// httpError()
    Http(u16, String),
    /// a ValidationException: the form's messages and the validation error response
    Validation(ValidationResult),
    /// another exception
    Orm(OrmError),
}

impl From<OrmError> for ActionError {
    fn from(e: OrmError) -> Self {
        match e.result {
            Some(result) if e.class == crate::orm::data_object::VALIDATION_EXCEPTION => ActionError::Validation(result),
            _ => ActionError::Orm(e),
        }
    }
}

/// An action result of the ItemRequest for the toplevel controller
pub enum ItemResponse {
    /// an ajax view(): the rendered form
    Html(String),
    /// not ajax: `$controller->customise(['Content' => $return])`
    Content(String),
    /// an ajax edit(): the PjaxResponseNegotiator answer for these fragments
    Negotiate {
        /// the rendered form (`CurrentForm`/`Content` fragment)
        form: String,
        /// the rendered breadcrumbs (`Breadcrumbs` fragment)
        breadcrumbs: String,
    },
    /// httpError()
    Error(u16, String),
    /// `$controller->redirect($url)`; `pjax_content`: the request's X-Pjax header was set to `Content`
    Redirect {
        /// the redirect target
        url: String,
        /// the request's X-Pjax header was `Content`
        pjax_content: bool,
    },
}

/// `GridFieldDetailForm_ItemRequest`: the edit/view form of one record of a GridField.
pub struct GridFieldDetailFormItemRequest {
    /// The GridField the record belongs to.
    pub grid_field: Rc<GridField>,
    /// The record being viewed or edited.
    pub record: Rc<dyn DetailRecord>,
    /// What the item request takes from its controllers.
    pub ctx: ItemRequestContext,
    /// `$cachedGridFieldItemAdjacencies`: the IDs around the current page by the GridField state
    cached_adjacencies: std::cell::RefCell<Vec<(String, Vec<i64>)>>,
}

impl GridFieldDetailFormItemRequest {
    /// `GridFieldDetailForm_ItemRequest::__construct()` (the PHP component, popup controller and name come through `grid_field` and `ctx`).
    pub fn new(grid_field: Rc<GridField>, record: Rc<dyn DetailRecord>, ctx: ItemRequestContext) -> GridFieldDetailFormItemRequest {
        GridFieldDetailFormItemRequest { grid_field, record, ctx, cached_adjacencies: Default::default() }
    }

    fn member(&self) -> Option<&Member> {
        self.ctx.current_member.as_deref()
    }

    /// Link()
    pub fn link(&self, action: &str) -> String {
        let id = self.record.id();
        let id = if id != 0 { id.to_string() } else { "new".to_string() };
        join_links(&[&self.grid_field.link("item"), &id, action])
    }

    fn component(&self) -> Option<Rc<dyn super::grid_field::GridFieldComponent>> {
        self.grid_field.components().into_iter().find(|c| c.class() == grid_field_detail_form::CLASS)
    }

    /// view()
    pub fn view(&self, r: &Renderer, ds: &DataStore, is_ajax: bool) -> ItemResponse {
        // Assume item can be viewed if canView() isn't implemented
        if !self.record.can_view(self.member()) {
            return self.view_permissions_failure(r.engine);
        }
        let form = match self.item_edit_form(r, ds) {
            Ok(f) => f,
            Err(e) => return e,
        };
        form.make_readonly();
        let data = ArrayData::new([("Backlink", Value::text(self.ctx.toplevel_link.as_str())), ("ItemEditForm", Value::html(form.for_template(r)))]);
        let ret = self.render_templates(r, data.value());
        if is_ajax {
            ItemResponse::Html(ret)
        } else {
            ItemResponse::Content(ret)
        }
    }

    /// edit()
    pub fn edit(self: &Rc<Self>, r: &Renderer, ds: &DataStore, is_ajax: bool) -> ItemResponse {
        let form = match self.item_edit_form(r, ds) {
            Ok(f) => f,
            Err(e) => return e,
        };
        // $controller->hasMethod('Backlink') ? $controller->Backlink() : $controller->Link()
        let data = ArrayData::new([("Backlink", Value::text(self.ctx.toplevel_link.as_str())), ("ItemEditForm", Value::html(form.for_template(r)))]);
        let ret = self.render_templates(r, data.value());
        if is_ajax {
            ItemResponse::Negotiate { form: ret, breadcrumbs: self.breadcrumbs_fragment(r) }
        } else {
            // If not requested by ajax, we need to render it within the controller context+template
            ItemResponse::Content(ret)
        }
    }

    /// `renderWith($this->getTemplates())`
    fn render_templates(&self, r: &Renderer, scope: Value) -> String {
        match r.engine.find_template_typed(&[(CLASS.to_string(), None)], None) {
            Some(t) => r.render_template(&t, scope, HashMap::new()),
            None => String::new(),
        }
    }

    /// The `Breadcrumbs` fragment of getResponseNegotiator()
    pub fn breadcrumbs_fragment(self: &Rc<Self>, r: &Renderer) -> String {
        let scope = Value::Obj(Rc::new(ItemRequestView { req: self.clone(), breadcrumbs: self.breadcrumbs(r.engine) }));
        match r.engine.find_template_typed(&[("SilverStripe\\Admin\\CMSBreadcrumbs".to_string(), Some("Includes"))], None) {
            Some(t) => r.render_template(&t, scope, HashMap::new()),
            None => String::new(),
        }
    }

    fn view_permissions_failure(&self, e: &Engine) -> ItemResponse {
        ItemResponse::Error(
            403,
            e.t(
                &format!("{CLASS}.ViewPermissionsFailure"),
                "It seems you don't have the necessary permissions to view \"{ObjectTitle}\"",
                &[("ObjectTitle", self.record.singular_name(e))],
            ),
        )
    }

    /// ItemEditForm()
    pub fn item_edit_form(&self, r: &Renderer, ds: &DataStore) -> Result<Rc<Form>, ItemResponse> {
        let e = r.engine;
        // Assume item can be viewed if canView() isn't implemented
        if !self.record.can_view(self.member()) {
            return Err(self.view_permissions_failure(e));
        }

        // GridFieldDetailForm::getFields() is not set: the record's getCMSFields()
        let fields = self.record.cms_fields(e, ds, self.member());

        // GridFieldDetailForm::handleItem(): the record's getCMSCompositeValidator()
        let validator = self.record.cms_composite_validator(ds);
        let form = Form::new(&[], "ItemEditForm", Some(fields), Some(self.get_form_actions(r)), Some(validator), self.ctx.security_token.clone());
        form.set_controller_link(Some(&self.link("")));
        // Form::__construct() with a controller: restoreFormState() (the messages)
        if let Some(result) = self.ctx.restore_result.borrow().as_ref() {
            form.load_messages_from(result);
        }

        // loadDataFrom(): the values are loaded by cms_fields(); its Fields() adds the SecurityID field
        let _ = form.fields();

        if self.record.id() != 0 && !self.record.can_edit(self.member()) {
            // Restrict editing of existing records
            form.make_readonly();
            // Hack to re-enable delete button if user can delete
            if self.record.can_delete(self.member()) {
                if let Some(f) = form.actions().field_by_name("action_doDelete") {
                    f.borrow_mut().set_readonly(false);
                }
            }
        } else if self.record.id() == 0 && !self.record.can_create(self.member()) {
            // Restrict creation of new records
            form.make_readonly();
        }

        if self.ctx.is_admin_controller {
            // Always show with base template (full width, no other panels),
            // regardless of overloaded CMS controller templates.
            form.set_templates(vec![("SilverStripe\\Admin\\LeftAndMain_EditForm".to_string(), Some("Includes"))]);
            form.add_extra_class("cms-content cms-edit-form center fill-height flexbox-area-grow");
            form.set_attribute("data-pjax-fragment", "CurrentForm Content");
            if form.fields().has_tab_set() {
                if let Ok(root) = form.fields().find_or_make_tab("Root", None) {
                    root.borrow_mut().base_mut().template = Some("SilverStripe\\Forms\\CMSTabSet".to_string());
                }
                form.add_extra_class("cms-tabset");
            }
            form.set_dynamic_data("Backlink", Value::text(self.get_back_link()));
        }

        form.set_controller_value(Value::Obj(Rc::new(ItemRequestView { req: Rc::new(self.shallow_clone()), breadcrumbs: self.breadcrumbs(e) })));

        // Check if the the record is a DataObject and if that DataObject requires sudo mode
        // If so then require sudo mode for the item edit form
        if self.record.require_sudo_mode() {
            form.require_sudo_mode(true, self.ctx.sudo_mode_active);
        }
        Ok(form)
    }

    fn shallow_clone(&self) -> GridFieldDetailFormItemRequest {
        GridFieldDetailFormItemRequest {
            grid_field: self.grid_field.clone(),
            record: self.record.clone(),
            ctx: ItemRequestContext {
                parent_breadcrumbs: self.ctx.parent_breadcrumbs.clone(),
                toplevel_link: self.ctx.toplevel_link.clone(),
                is_admin_controller: self.ctx.is_admin_controller,
                security_token: self.ctx.security_token.clone(),
                sudo_mode_active: self.ctx.sudo_mode_active,
                current_member: self.ctx.current_member.clone(),
                update_form_actions: self.ctx.update_form_actions.clone(),
                restore_result: RefCell::new(self.ctx.restore_result.borrow().clone()),
                list_relation: self.ctx.list_relation.clone(),
            },
            cached_adjacencies: Default::default(),
        }
    }

    /// getRightGroupField()
    fn get_right_group_field(&self, r: &Renderer) -> FieldRc {
        let e = r.engine;
        let mut right_group = CompositeField::new(vec![]);
        right_group.set_name("RightGroup");
        right_group.base_mut().add_extra_class("ms-auto");
        right_group.base_mut().field_holder_template = Some("SilverStripe\\Forms\\CompositeField_holder_buttongroup".to_string());

        let mut previous_and_next_group = CompositeField::new(vec![]);
        previous_and_next_group.set_name("PreviousAndNextGroup");
        previous_and_next_group.base_mut().add_extra_class("btn-group--circular me-2");
        previous_and_next_group.base_mut().field_holder_template = Some("SilverStripe\\Forms\\CompositeField_holder_buttongroup".to_string());
        let previous_and_next_group = rc(previous_and_next_group);

        let component = self.component();
        let detail_form = component.as_ref().and_then(|c| c.as_any().downcast_ref::<GridFieldDetailForm>());
        let has_paginator = self.grid_field.components().iter().any(|c| c.class() == super::grid_field_paginator::CLASS);
        let grid_state = Json::Map(self.grid_field.with_state(|s| s.to_array())).encode();

        if let (Some(component), true) = (detail_form, has_paginator) {
            if component.get_show_pagination() {
                // getPreviousRecordID() / getNextRecordID(): each resets the adjacencies cache
                self.cached_adjacencies.borrow_mut().clear();
                let previous_is_disabled = self.get_adjacent_record_id(-1, r).is_none();
                self.cached_adjacencies.borrow_mut().clear();
                let next_is_disabled = self.get_adjacent_record_id(1, r).is_none();
                let previous_title = e.translate(&format!("{CLASS}.PREVIOUS"), "Go to previous record");
                let next_title = e.translate(&format!("{CLASS}.NEXT"), "Go to next record");

                for (offset, ty) in [(-1, "previous"), (1, "next")] {
                    let is_disabled = if ty == "previous" { previous_is_disabled } else { next_is_disabled };
                    let title = if ty == "previous" { &previous_title } else { &next_title };
                    let open_class = if ty == "previous" { "left-open" } else { "right-open" };
                    let mut class = format!("btn btn-secondary font-icon-{open_class} action--{ty} discard-confirmation");
                    let mut attrs: Vec<(&str, PhpValue)> = vec![("title", PhpValue::str(title.as_str())), ("aria-label", PhpValue::str(title.as_str()))];
                    let mut extra: Vec<(&str, PhpValue)> = vec![];
                    if is_disabled {
                        class.push_str(" disabled");
                        extra.push(("aria-disabled", PhpValue::str("true")));
                    } else {
                        let state = self.get_grid_state_for_adjacent_record(offset, r);
                        extra.push(("data-grid-state", PhpValue::Str(Json::Map(state.to_array()).encode())));
                        extra.push(("href", PhpValue::Str(self.get_edit_link_for_adjacent_record(offset, r))));
                    }
                    attrs.push(("class", PhpValue::Str(class)));
                    attrs.extend(extra);
                    let link = rc(LiteralField::new(&format!("{ty}-record"), &HTML::create_tag("a", &attrs, None)));
                    let children = previous_and_next_group.borrow().as_composite().unwrap().children.clone();
                    children.push(link);
                }
            }
        }

        right_group.children.push(previous_and_next_group);

        if detail_form.is_some_and(|c| c.get_show_add()) && self.record.can_create(self.member()) {
            let title = e.translate(&format!("{CLASS}.NEW"), "Add new record");
            right_group.children.push(rc(LiteralField::new(
                "new-record",
                &HTML::create_tag(
                    "a",
                    &[
                        ("href", PhpValue::Str(join_links(&[&self.grid_field.link("item"), "new"]))),
                        ("data-grid-state", PhpValue::Str(grid_state)),
                        ("title", PhpValue::str(title.as_str())),
                        ("aria-label", PhpValue::str(title.as_str())),
                        ("class", PhpValue::str("btn btn-primary font-icon-plus-thin btn--circular action--new discard-confirmation")),
                    ],
                    None,
                ),
            )));
        }
        rc(right_group)
    }

    /// getFormActions()
    fn get_form_actions(&self, r: &Renderer) -> FieldList {
        let e = r.engine;
        let actions = FieldList::new(vec![]);
        let mut major_actions = CompositeField::new(vec![]);
        major_actions.set_name("MajorActions");
        major_actions.base_mut().field_holder_template = Some("SilverStripe\\Forms\\CompositeField_holder_buttongroup".to_string());
        let major_actions = rc(major_actions);
        actions.push(major_actions.clone());

        if self.record.id() != 0 {
            // existing record
            if self.record.can_edit(self.member()) {
                let no_changes_classes = "btn-outline-primary";
                let mut save = FormAction::new("doSave", &e.translate("SilverStripe\\Forms\\GridField\\GridFieldDetailForm.Save", "Save"));
                save.icon = Some("tick".into());
                save.base_mut().set_attribute("data-icon-alternate", "save");
                save.base_mut().add_extra_class(no_changes_classes);
                save.base_mut().set_attribute("data-btn-alternate-add", "btn-primary");
                save.base_mut().set_attribute("data-btn-alternate-remove", no_changes_classes);
                save.use_button_tag = true;
                save.base_mut().set_attribute("data-text-alternate", e.translate("SilverStripe\\CMS\\Controllers\\CMSMain.SAVEDRAFT", "Save"));
                let children = major_actions.borrow().as_composite().unwrap().children.clone();
                children.push(rc(save));
            }

            if self.record.can_delete(self.member()) {
                let mut delete = FormAction::new("doDelete", &e.translate("SilverStripe\\Forms\\GridField\\GridFieldDetailForm.Delete", "Delete"));
                delete.use_button_tag = true;
                delete.icon = Some("trash-bin".into());
                delete.base_mut().add_extra_class("btn-outline-danger btn-hide-outline action--delete");
                actions.insert_after("MajorActions", rc(delete), false);
            }

            // HiddenField::create($manager->getStateKey($this->gridField), null, $gridState): the value is the
            // GridState object, json_encode()d without public properties
            actions.push(rc(HiddenField::new(&self.grid_field.state_key(), None, PhpValue::str("{}"))));

            actions.push(self.get_right_group_field(r));
        } else {
            // adding new record: Change the Save label to 'Create'
            let mut create = FormAction::new("doSave", &e.translate("SilverStripe\\Forms\\GridField\\GridFieldDetailForm.Create", "Create"));
            create.use_button_tag = true;
            create.icon = Some("plus-thin".into());
            create.base_mut().add_extra_class("btn-primary");
            let children = major_actions.borrow().as_composite().unwrap().children.clone();
            children.push(rc(create));

            // Add a Cancel link which is a button-like link and link back to one level up.
            let crumbs = self.breadcrumb_items(e);
            if crumbs.len() >= 2 {
                let one_level_up = crumbs[crumbs.len() - 2].1.clone().unwrap_or_default();
                let text = format!(
                    "<a class=\"{}\" href=\"{}\">{}</a>",
                    "crumb btn btn-secondary cms-panel-link",
                    one_level_up,
                    e.translate("SilverStripe\\Forms\\GridField\\GridFieldDetailForm.CancelBtn", "Cancel")
                );
                actions.insert_after("MajorActions", rc(LiteralField::new("cancelbutton", &text)), false);
            }
        }

        for f in &self.ctx.update_form_actions {
            f(&actions);
        }
        actions
    }

    /// getModelName(): i18n_singular_name()
    fn get_model_name(&self, e: &Engine) -> String {
        self.record.singular_name(e)
    }

    /// doSave(): the record saved from the form, the session message, X-Status and redirectAfterSave(). `ds`
    /// writes the record; `in_list`: whether the GridField's list still contains the record of an ID.
    pub fn do_save(
        self: &Rc<Self>,
        form: &Rc<Form>,
        data: &PhpValue,
        r: &Renderer,
        ds: &DataStore,
        session: &mut Session,
        is_ajax: bool,
        in_list: &dyn Fn(i64) -> bool,
    ) -> Result<ActionResult, ActionError> {
        let e = r.engine;
        let is_new_record = self.record.id() == 0;

        // Check permission
        if !self.record.can_edit(self.member()) {
            return Err(ActionError::Http(
                403,
                e.t(
                    &format!("{CLASS}.EditPermissionsFailure"),
                    "It seems you don't have the necessary permissions to edit \"{ObjectTitle}\"",
                    &[("ObjectTitle", self.get_model_name(e))],
                ),
            ));
        }

        // Save from form data
        let obj = self.save_form_into_record(data, form, e, ds)?;
        let id = obj.id();
        let record = self.record.saved(ds, &obj).ok_or_else(|| ActionError::Http(404, String::new()))?;
        let saved = Rc::new(GridFieldDetailFormItemRequest { grid_field: self.grid_field.clone(), record, ctx: self.shallow_clone().ctx, cached_adjacencies: Default::default() });

        let title = saved.record.title().unwrap_or_default();
        let link = format!("<a href=\"{}\">\"{}\"</a>", saved.link("edit"), crate::view::dbfield::raw2xml(&title));
        let message = e.t(
            "SilverStripe\\Forms\\GridField\\GridFieldDetailForm.Saved",
            "Saved {name} {link}",
            &[("name", crate::view::dbfield::raw2xml(&self.get_model_name(e))), ("link", link)],
        );
        form.session_message(session, &message, "good", crate::forms::validation::CAST_HTML);

        let message = e.t(
            &format!("{CLASS}.SAVETOASTMESSAGE"),
            "Saved {type} \"{title}\" successfully.",
            &[("type", saved.record.singular_name(e)), ("title", title)],
        );
        let x_status = crate::control::rawurlencode(&message);

        // Redirect after save: redirectAfterSave()
        let response = if is_new_record {
            ItemResponse::Redirect { url: saved.link(""), pjax_content: false }
        } else if in_list(id) {
            // Return new view, as we can't do a "virtual redirect" via the CMS Ajax
            // to the same URL (it assumes that its content is already current, and doesn't reload)
            *saved.ctx.restore_result.borrow_mut() = form.get_session_validation_result(session);
            let res = saved.edit(r, ds, is_ajax);
            // Form::forTemplate(): clearMessage() clears the form state
            session.clear(ITEM_EDIT_FORM_SESSION_RESULT);
            session.clear(ITEM_EDIT_FORM_SESSION_DATA);
            res
        } else {
            // Changes to the record properties might've excluded the record from
            // a filtered list, so return back to the main view if it can't be found
            ItemResponse::Redirect { url: String::new(), pjax_content: true }
        };
        Ok(ActionResult { response, x_status: Some(x_status) })
    }

    /// saveFormIntoRecord(): the written record. The fields that save a relation of a new record (an
    /// UnsavedRelationList in PHP) are saved after write().
    fn save_form_into_record(&self, data: &PhpValue, form: &Rc<Form>, e: &Engine, ds: &DataStore) -> Result<DataObject, ActionError> {
        if self.record.id() == 0 && !self.record.can_create(self.member()) {
            return Err(ActionError::Http(
                403,
                e.t(
                    &format!("{CLASS}.CreatePermissionsFailure"),
                    "It seems you don't have the necessary permissions to create \"{ObjectTitle}\"",
                    &[("ObjectTitle", self.get_model_name(e))],
                ),
            ));
        }
        // Check object matches the correct classname (the conversion to a subclass is not ported)
        if let Some(class) = data.get("ClassName").map(|v| v.to_php_string()) {
            if class != self.record.class_name() {
                let list_class = self.grid_field.model.class.clone();
                if !crate::orm::data_object_schema::DataObjectSchema::ancestry(&class).iter().any(|c| *c == list_class) {
                    return Err(ActionError::Http(
                        403,
                        e.t(&format!("{CLASS}.ClassNameNotAllowed"), "Cannot change record type to \"{ClassName}\"", &[("ClassName", class)]),
                    ));
                }
                return Err(ActionError::Orm(OrmError::logic("the conversion to another ClassName is not ported")));
            }
        }
        let Some(mut record) = self.record.data_object(ds)? else { return Err(ActionError::Http(404, String::new())) };

        // Form::saveInto($record)
        record.invoke_with_extensions(ds, "onBeforeFormSaveInto")?;
        let mut last = None;
        let mut deferred = vec![];
        for (name, field) in form.fields().saveable_fields() {
            if name == "ClassName" {
                last = Some(field);
            } else if name != "ID" {
                if record.id() == 0 && field.borrow().saves_relation(&record) {
                    deferred.push(field);
                } else {
                    field.borrow().save_into(ds, &mut record)?;
                }
            }
        }
        if let Some(f) = last {
            f.borrow().save_into(ds, &mut record)?;
        }
        record.invoke_with_extensions(ds, "onAfterFormSaveInto")?;
        record.write(ds)?;
        // DataObject::writeRelations(): the UnsavedRelationLists of a new record
        for field in deferred {
            field.borrow().save_into(ds, &mut record)?;
        }
        // https://github.com/silverstripe/silverstripe-assets/issues/365
        let hooks: Vec<OnAfterSave> = ON_AFTER_SAVE.read().map(|h| h.clone()).unwrap_or_default();
        // `$record->Title` of a class without a Title field is its getTitle() (Member: "Surname, FirstName")
        if !hooks.is_empty() && crate::orm::data_object_schema::DataObjectSchema::field_spec(record.class(), "Title").is_none() {
            if let Some(title) = self.record.saved(ds, &record).and_then(|r| r.title()) {
                record.set_field("Title", PhpValue::Str(title));
            }
        }
        on_after_save(ds, &mut record, &e.i18n)?;
        // `$list->add($this->record)`: a DataList does nothing, a ManyManyList adds the join row
        if let Some((class, parent_id, name)) = &self.ctx.list_relation {
            if let Some(parent) = DataObject::get_by_id(ds, class, *parent_id)? {
                if let Some(list) = crate::orm::many_many_list::ManyManyList::for_relation(&parent, name) {
                    list.add(ds, record.id())?;
                }
            }
        }
        Ok(record)
    }

    /// doDelete(): the record deleted, the session message of the toplevel controller's EditForm (`back_form`,
    /// an AdminController) and the redirect to getBackLink() with X-Pjax `Content`
    pub fn do_delete(&self, form: &Rc<Form>, back_form_name: Option<&str>, e: &Engine, ds: &DataStore, session: &mut Session) -> Result<ActionResult, ActionError> {
        if !self.record.can_delete(self.member()) {
            let mut result = ValidationResult::new();
            result.add_error(&e.translate("SilverStripe\\Forms\\GridField\\GridFieldDetailForm.DeletePermissionsFailure", "No delete permissions"), "error");
            return Err(ActionError::Validation(result));
        }
        let Some(mut record) = self.record.data_object(ds)? else { return Err(ActionError::Http(404, String::new())) };
        record.delete(ds)?;

        let message = e.t(
            "SilverStripe\\Forms\\GridField\\GridFieldDetailForm.Deleted",
            "Deleted {type} \"{name}\"",
            &[("type", crate::view::dbfield::raw2xml(&self.get_model_name(e))), ("name", crate::view::dbfield::raw2xml(&self.record.deleted_title().unwrap_or_default()))],
        );
        match back_form_name {
            // `$toplevelController->getEditForm()->sessionMessage()`
            Some(name) if self.ctx.is_admin_controller => {
                let key = format!("FormInfo.{name}.result");
                let mut result = session.get(&key).and_then(|v| ValidationResult::parse(&v.to_php_string())).unwrap_or_default();
                result.add_field_message("", &message, "good", crate::forms::validation::CAST_HTML);
                session.set(&key, PhpValue::Str(result.serialize()));
            }
            _ => form.session_message(session, &message, "good", crate::forms::validation::CAST_HTML),
        }

        //when an item is deleted, redirect to the parent controller
        Ok(ActionResult { response: ItemResponse::Redirect { url: self.get_back_link(), pjax_content: true }, x_status: Some(crate::control::rawurlencode(&message)) })
    }

    /// getBackLink()
    fn get_back_link(&self) -> String {
        let mut backlink = String::new();
        if self.ctx.is_admin_controller {
            if let Some(parents) = &self.ctx.parent_breadcrumbs {
                if let Some((_, Some(link))) = parents.last() {
                    backlink = link.clone();
                }
            }
        }
        if backlink.is_empty() {
            backlink = self.ctx.toplevel_link.clone();
        }
        self.grid_field.add_all_state_to_url(&backlink)
    }

    /// The paginator state (currentPage, itemsPerPage) – getGridFieldPaginatorState()
    fn paginator_state(&self) -> Option<(i64, i64)> {
        self.grid_field.with_state(|s| {
            let p = s.child("GridFieldPaginator");
            let int = |j: Option<&Json>| match j {
                Some(Json::Int(i)) => Some(*i),
                Some(Json::Str(s)) => s.parse().ok(),
                Some(Json::Float(f)) => Some(*f as i64),
                _ => None,
            };
            Some((int(p.get("currentPage"))?, int(p.get("itemsPerPage"))?))
        })
    }

    /// getGridFieldItemAdjacencies(): the IDs around the current page
    /// (`getManipulatedList()->limit($limit, $limitOffset)->column('ID')`), cached by the GridField state
    fn get_grid_field_item_adjacencies(&self, r: &Renderer) -> Vec<i64> {
        let Some((current_page, items_per_page)) = self.paginator_state() else { return vec![] };
        let key = Json::Map(self.grid_field.with_state(|s| s.to_array())).encode();
        if let Some((_, ids)) = self.cached_adjacencies.borrow().iter().find(|(k, _)| *k == key) {
            return ids.clone();
        }
        let limit = items_per_page + 2;
        let limit_offset = (items_per_page * (current_page - 1) - 1).max(0);
        let ids = self.grid_field.manipulated_list(r).limit(Some(limit), limit_offset).ids();
        self.cached_adjacencies.borrow_mut().push((key, ids.clone()));
        ids
    }

    /// getGridStateForAdjacentRecord()
    fn get_grid_state_for_adjacent_record(&self, offset: i64, r: &Renderer) -> GridStateData {
        let map = self.get_grid_field_item_adjacencies(r);
        let index = map.iter().position(|id| *id == self.record.id()).map(|i| i as i64).unwrap_or(0);
        let position = index + offset;
        let (current_page, items_per_page) = self.paginator_state().unwrap_or((1, 0));
        let mut page = current_page;
        let has_more_pages = self.get_num_pages(r) > current_page;
        if position == 0 && current_page > 1 {
            page = current_page - 1;
        } else if has_more_pages && position >= items_per_page {
            page = current_page + 1;
        }
        let mut state = self.grid_field.with_state(|s| s.clone());
        state.child("GridFieldPaginator").set("currentPage", Json::Int(page));
        state
    }

    /// getEditLinkForAdjacentRecord()
    fn get_edit_link_for_adjacent_record(&self, offset: i64, r: &Renderer) -> String {
        let id = self.get_adjacent_record_id(offset, r).map(|i| i.to_string()).unwrap_or_default();
        let link = join_links(&[&self.grid_field.link(""), "item", &id]);
        let state = self.get_grid_state_for_adjacent_record(offset, r);
        // Get a dummy gridfield so we can set some future state without affecting the current gridfield:
        // getState(false)->setValue($state) merges the state's toArray() into fresh data (no defaults)
        let mut fresh = super::grid_state::GridState::default();
        fresh.set_value(&Json::Map(state.to_array()).encode());
        self.grid_field.add_all_state_to_url_with(&link, &fresh.value())
    }

    /// getAdjacentRecordID()
    fn get_adjacent_record_id(&self, offset: i64, r: &Renderer) -> Option<i64> {
        let map = self.get_grid_field_item_adjacencies(r);
        if map.is_empty() {
            return None;
        }
        // array_search() false + offset
        let index = map.iter().position(|id| *id == self.record.id()).map(|i| i as i64).unwrap_or(0);
        let position = index + offset;
        if position < 0 {
            return None;
        }
        map.get(position as usize).copied()
    }

    /// getNumPages(): `NumPages` of GridFieldPaginator::getTemplateParameters() (the item count of its last
    /// getManipulatedData())
    fn get_num_pages(&self, r: &Renderer) -> i64 {
        self.grid_field
            .components()
            .iter()
            .find_map(|c| c.as_any().downcast_ref::<super::grid_field_paginator::GridFieldPaginator>().map(|p| p.template_parameters(&self.grid_field, r)))
            .flatten()
            .and_then(|d| match d.get_field("NumPages") {
                Some(Value::Int(n)) => Some(*n),
                _ => None,
            })
            .unwrap_or(1)
    }

    /// Breadcrumbs() as (Title, Link, Extra); empty when the popup controller has no Breadcrumbs()
    pub fn breadcrumb_items(&self, e: &Engine) -> Vec<(String, Option<String>, Option<String>)> {
        let Some(parents) = &self.ctx.parent_breadcrumbs else { return vec![] };
        let mut items: Vec<(String, Option<String>, Option<String>)> = parents.iter().map(|(t, l)| (t.clone(), l.clone(), None)).collect();
        if self.record.id() != 0 {
            let title = self.record.title().filter(|t| !t.is_empty()).unwrap_or_else(|| format!("#{}", self.record.id()));
            items.push((title, Some(self.link("")), None));
        } else {
            items.push((
                e.t("SilverStripe\\Forms\\GridField\\GridField.NewRecord", "New {type}", &[("type", self.record.singular_name(e))]),
                None,
                None,
            ));
        }
        for item in items.iter_mut() {
            if let Some(l) = item.1.as_mut() {
                *l = self.grid_field.add_all_state_to_url(l);
            }
        }
        let status_flags = self.record.status_flag_markup("badge--breadcrumbs");
        if !status_flags.is_empty() {
            if let Some(last) = items.last_mut() {
                last.2 = Some(status_flags);
            }
        }
        items
    }

    /// Breadcrumbs()
    pub fn breadcrumbs(&self, e: &Engine) -> Vec<Value> {
        self.breadcrumb_items(e)
            .into_iter()
            .map(|(title, link, extra)| {
                let mut fields = vec![("Title", Value::text(title)), ("Link", link.map(Value::text).unwrap_or(Value::Bool(false)))];
                if let Some(x) = extra {
                    fields.push(("Extra", Value::html(x)));
                }
                ArrayData::new(fields).value()
            })
            .collect()
    }
}

/// The ItemRequest as template scope (`$Controller` of the ItemEditForm)
pub struct ItemRequestView {
    /// The item request.
    pub req: Rc<GridFieldDetailFormItemRequest>,
    /// The breadcrumbs (`Breadcrumbs()`), as template values.
    pub breadcrumbs: Vec<Value>,
}

impl ViewData for ItemRequestView {
    fn lookup(&self, name: &str, _args: &[Value], _r: &Renderer) -> Option<Value> {
        Some(match name {
            "breadcrumbs" => Value::List(Rc::new(self.breadcrumbs.clone())),
            "link" => Value::text(self.req.link("")),
            // not methods of the ItemRequest
            "editformtools" | "linkpreview" | "currentrecordid" | "currentrecord" => Value::Null,
            _ => return None,
        })
    }
}
