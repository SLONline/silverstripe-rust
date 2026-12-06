//! `SilverStripe\VersionedAdmin\Extensions\ArchiveRestoreAction` – the "Restore to draft" action of an archived
//! record's ItemEditForm in ArchiveAdmin, with the `item/<ID>` request of the archive GridField
//! (VersionedGridFieldItemRequest with GridFieldDetailFormPreviewExtension and this extension).
//!
//! The record of an item is the latest version of an archived page (Versioned::getRemovedFromDraft()); its
//! CMS fields come from the class's HistoryRecord::version_record() (SiteTree in silverstripe/cms).

use std::collections::HashMap;
use std::rc::Rc;

use admin::admin_root_controller::{error_response, plain_error};
use admin::left_and_main::{EditFormRecord, LeftAndMain};
use admin::model_admin;
use framework::array_data::ArrayData;
use framework::control::session::Session;
use framework::control::Response;
use framework::forms::field_list::FieldList;
use framework::forms::form::{Form, SecurityToken, MERGE_AS_INTERNAL_VALUE};
use framework::forms::form_action::FormAction;
use framework::forms::form_field::{rc, FormFieldTrait};
use framework::forms::grid_field::grid_field::GridField;
use framework::forms::grid_field::grid_field_detail_form_item_request::{
    DetailRecord, GridFieldDetailFormItemRequest, ItemRequestContext, ItemResponse, CLASS as ITEM_REQUEST,
};
use framework::forms::literal_field::LiteralField;
use framework::forms::validation::{ValidationResult, CAST_HTML};
use framework::orm::data_object::DataObject;
use framework::orm::{DataStore, Stage};
use framework::php_serialize::PhpValue;
use framework::security::Member;
use framework::view::dbfield::raw2xml;
use framework::view::render::Renderer;
use framework::view::value::Value;
use framework::view::Engine;
use versioned::versioned as v;

use crate::controllers::history_viewer_controller::{record_methods, HistoryRecord};

const RESTORE_ACTION: &str = "SilverStripe\\Versioned\\RestoreAction";
const VERSIONED: &str = "SilverStripe\\Versioned\\Versioned";

/// An archived record of the archive list: its latest version
pub struct ArchivedRecord {
    class: &'static str,
    object: DataObject,
    methods: &'static dyn HistoryRecord,
    st: Rc<admin::admin_controller::AdminRequest>,
    /// the version record's CMS fields with its values (getCMSFields() + loadDataFrom())
    fields: FieldList,
    /// the version record of the form (navigator, readonly state)
    edit_record: Box<dyn EditFormRecord>,
    on_live: bool,
}

impl ArchivedRecord {
    /// the latest version of record `id` of `class` (a static class name of the list's models)
    pub fn load(lam: &Rc<LeftAndMain>, class: &'static str, id: i64, r: &Renderer) -> Option<ArchivedRecord> {
        let st = lam.st.clone();
        let object = v::get_latest_version(&st.store, class, id).ok()??;
        let methods = record_methods(object.class())?;
        let edit_record = methods.version_record(&st, &object)?;
        let fields = edit_record.get_cms_fields(r);
        // Form::loadDataFrom($record) of the ItemEditForm
        let loader = Form::new(&[], "ItemEditForm", Some(fields.clone()), Some(FieldList::new(vec![])), None, None);
        loader.load_data_from(&edit_record.load_data(), MERGE_AS_INTERNAL_VALUE, &[]);
        let on_live = v::get_versionnumber_by_stage(&st.store, &object.base_class(), Stage::Live, id).ok().flatten().is_some();
        Some(ArchivedRecord { class, object, methods, st, fields, edit_record, on_live })
    }

    /// `$record instanceof File ? $record->exists() : true`
    fn has_file_saved(&self) -> bool {
        use framework::orm::data_object_schema::DataObjectSchema;
        if !DataObjectSchema::ancestry(self.object.class()).iter().any(|c| c == assets::FILE_CLASS) {
            return true;
        }
        let (filename, hash) = (self.object.get_str("FileFilename"), self.object.get_str("FileHash"));
        !filename.is_empty() && assets::store::AssetStore::new(&self.st.store.base_path).exists(&filename, &hash, "")
    }

    /// Versioned::canRestoreToDraft(): canEdit()
    fn can_restore_to_draft(&self) -> bool {
        self.methods.can_edit(&self.st, &self.object)
    }

    /// RestoreAction::shouldRestoreToRoot()
    fn should_restore_to_root(&self, ds: &DataStore) -> bool {
        versioned::restore_action::RestoreAction::should_restore_to_root(ds, &self.object).unwrap_or(false)
    }

    /// getStatusFlags(): archived, or deleted from draft but published
    fn status_flag(&self, e: &Engine) -> (&'static str, String, String) {
        if self.on_live {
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
}

/// The status flag badges of an archived record (DataObject::getStatusFlagMarkup())
pub fn status_flag_markup(flag: &(&str, String, String), css_class: &str) -> String {
    let (class, text, title) = flag;
    let mut classes = format!("badge status-{class}");
    if !css_class.is_empty() {
        classes.push(' ');
        classes.push_str(css_class);
    }
    format!("<span class=\"{classes}\" title=\"{}\">{}</span>", raw2xml(title), raw2xml(text))
}

/// The record with the Engine it renders its flag with (DetailRecord::status_flag_markup() gets none)
struct Detail {
    record: Rc<ArchivedRecord>,
    flag: (&'static str, String, String),
    singular: String,
}

impl DetailRecord for Detail {
    fn id(&self) -> i64 {
        self.record.object.id()
    }
    fn class_name(&self) -> &'static str {
        self.record.class
    }
    fn load_by_id(&self, _ds: &DataStore, _id: i64) -> Option<Rc<dyn DetailRecord>> {
        None
    }
    fn data_object(&self, _ds: &DataStore) -> Result<Option<DataObject>, framework::orm::data_object::OrmError> {
        Ok(Some(self.record.object.clone()))
    }
    fn title(&self) -> Option<String> {
        Some(self.record.object.get_str("Title"))
    }
    fn can_view(&self, _member: Option<&Member>) -> bool {
        self.record.methods.can_view(&self.record.st, &self.record.object)
    }
    fn can_edit(&self, _member: Option<&Member>) -> bool {
        self.record.edit_record.can_edit()
    }
    fn can_delete(&self, _member: Option<&Member>) -> bool {
        self.record.edit_record.can_delete()
    }
    fn can_create(&self, _member: Option<&Member>) -> bool {
        self.record.methods.can_create(&self.record.st, &self.record.object)
    }
    fn cms_fields(&self, _e: &Engine, _ds: &DataStore, _current: Option<&Member>) -> FieldList {
        self.record.fields.clone()
    }
    fn require_sudo_mode(&self) -> bool {
        false
    }
    fn singular_name(&self, _e: &Engine) -> String {
        self.singular.clone()
    }
    fn status_flag_markup(&self, css_class: &str) -> String {
        status_flag_markup(&self.flag, css_class)
    }
}

/// updateItemEditForm() of GridFieldDetailFormPreviewExtension and ArchiveRestoreAction
fn update_item_edit_form(lam: &Rc<LeftAndMain>, record: &ArchivedRecord, form: &Form, r: &Renderer) {
    let e = r.engine;
    // GridFieldDetailFormPreviewExtension: a CMSPreviewable record gets the preview controls
    if let Some(nav) = record.edit_record.navigator_record() {
        form.add_extra_class("cms-previewable");
        let html = lam.get_silver_stripe_navigator(&lam.navigator_for(nav), r);
        form.fields().push(rc(LiteralField::new("SilverStripeNavigator", &html)));
    }
    // ArchiveRestoreAction::shouldDisplayAction(): a versioned record that can be restored to draft (a File: only
    // when the file binary was archived)
    if record.has_file_saved() && record.can_restore_to_draft() {
        let to_root = record.should_restore_to_root(&lam.st.store);
        let (title, description) = if to_root {
            (
                e.translate(&format!("{RESTORE_ACTION}.RESTORE_TO_ROOT"), "Restore to draft at top level"),
                e.translate(&format!("{RESTORE_ACTION}.RESTORE_TO_ROOT_DESC"), "Restore the archived version to draft as a top level item"),
            )
        } else {
            (
                e.translate(&format!("{RESTORE_ACTION}.RESTORE"), "Restore to draft"),
                e.translate(&format!("{RESTORE_ACTION}.RESTORE_DESC"), "Restore the archived version to draft"),
            )
        };
        let mut action = FormAction::new("doRestore", &title);
        action.base_mut().description = Some(description);
        if to_root {
            action.base_mut().set_attribute("data-to-root", PhpValue::Bool(true));
        }
        action.base_mut().add_extra_class("btn-warning ArchiveAdmin__action--restore");
        action.icon = Some("back-in-time".into());
        action.use_button_tag = true;
        form.set_actions(FieldList::new(vec![rc(action)]));
        form.unset_validator();
    }
}

/// `renderWith($this->getTemplates())` of the item request
fn render_item(r: &Renderer, backlink: &str, form: &Form) -> String {
    let data = ArrayData::new([("Backlink", Value::text(backlink)), ("ItemEditForm", Value::html(form.for_template(r)))]);
    match r.engine.find_template_typed(&[(ITEM_REQUEST.to_string(), None)], None) {
        Some(t) => r.render_template(&t, data.value(), HashMap::new()),
        None => String::new(),
    }
}

/// `EditForm/field/<name>/item/<ID>[/<action>]` of the archive GridField `gf` (`model_class` its static class)
pub fn handle_item(
    lam: &Rc<LeftAndMain>,
    gf: GridField,
    model_class: &'static str,
    tab: &str,
    item_id: &str,
    tail: &[&str],
    r: &Renderer,
    session: &mut Session,
) -> Response {
    let e = r.engine;
    let store = &lam.st.store;
    // GridFieldDetailForm::handleItem(): a non-numeric ID is a new record (not ported for the archive)
    let n = PhpValue::str(item_id);
    if !n.is_numeric() {
        return plain_error(500, "");
    }
    let id = n.to_int();
    if !gf.list.iter().any(|rec| rec.id() == id) {
        return error_response(lam, r, 404, "That record was not found");
    }
    let Some(record) = ArchivedRecord::load(lam, model_class, id, r) else { return plain_error(500, "") };
    let record = Rc::new(record);
    let flag = record.status_flag(e);
    let singular = record.methods.i18n_singular_name(e, record.object.class());
    let detail = Rc::new(Detail { record: record.clone(), flag, singular });
    let ctx = ItemRequestContext {
        // ArchiveAdmin::Breadcrumbs(): the first item is the menu title
        parent_breadcrumbs: Some(crate::archive_admin::breadcrumbs(lam, r)),
        toplevel_link: lam.link(""),
        is_admin_controller: true,
        security_token: Some(SecurityToken { name: "SecurityID".into(), value: lam.st.security_id.clone() }),
        sudo_mode_active: lam.st.sudo_mode_active,
        current_member: lam.st.member.clone(),
        update_form_actions: vec![admin::forms::grid_field_detail_form_unsaved_changes_indicator_extension::update_form_actions],
        restore_result: Default::default(),
        list_relation: None,
    };
    let mut gf = gf;
    gf.request_has_action = true;
    let req = Rc::new(GridFieldDetailFormItemRequest::new(Rc::new(gf), detail, ctx));
    let item_action = match tail {
        [] => "index",
        [a] => *a,
        _ => return error_response(lam, r, 404, ""),
    };
    let is_ajax = lam.st.is_ajax();
    let form = || -> Result<Rc<Form>, ItemResponse> {
        let form = req.item_edit_form(r, store)?;
        update_item_edit_form(lam, &record, &form, r);
        Ok(form)
    };
    let res = match item_action.to_ascii_lowercase().as_str() {
        "view" => {
            if !req.record.can_view(lam.st.member.as_deref()) {
                return error_response(lam, r, 403, "");
            }
            match form() {
                Ok(f) => {
                    f.make_readonly();
                    let html = render_item(r, &lam.link(""), &f);
                    session.clear(model_admin_session_result());
                    if is_ajax {
                        ItemResponse::Html(html)
                    } else {
                        ItemResponse::Content(html)
                    }
                }
                Err(res) => res,
            }
        }
        "index" | "edit" => match form() {
            Ok(f) => {
                let html = render_item(r, &lam.link(""), &f);
                session.clear(model_admin_session_result());
                if is_ajax {
                    ItemResponse::Negotiate { form: html, breadcrumbs: req.breadcrumbs_fragment(r) }
                } else {
                    ItemResponse::Content(html)
                }
            }
            Err(res) => res,
        },
        "itemeditform" => {
            let f = match form() {
                Ok(f) => f,
                Err(res) => return model_admin::item_response(lam, r, &req, res, None),
            };
            return item_edit_form_submission(lam, r, &req, &record, &f, tab, session);
        }
        _ => return error_response(lam, r, 404, &format!("Action '{item_action}' isn't available on this handler.")),
    };
    model_admin::item_response(lam, r, &req, res, None)
}

fn model_admin_session_result() -> &'static str {
    framework::forms::grid_field::grid_field_detail_form_item_request::ITEM_EDIT_FORM_SESSION_RESULT
}

/// Form::httpSubmission() of the ItemEditForm, then doRestore()
fn item_edit_form_submission(
    lam: &Rc<LeftAndMain>,
    r: &Renderer,
    req: &Rc<GridFieldDetailFormItemRequest>,
    record: &ArchivedRecord,
    form: &Rc<Form>,
    tab: &str,
    session: &mut Session,
) -> Response {
    use framework::forms::form_request_handler::FormRequestHandler;
    let handler = FormRequestHandler::new(form.clone());
    let sub = match handler.http_submission(&lam.st.http, session, &r.engine.i18n, Some(r)) {
        Ok(sub) => sub,
        Err(res) if res.status >= 400 => return error_response(lam, r, res.status, &res.body),
        Err(res) => return res,
    };
    let func = sub.func_name.clone().unwrap_or_default();
    // without the restore action (shouldDisplayAction()) doRestore is no action of the VersionedGridFieldItemRequest
    if func.eq_ignore_ascii_case("doRestore") && !(record.has_file_saved() && record.can_restore_to_draft()) {
        return plain_error(403, &format!("Action \"{func}\" not allowed on controller (Class: SilverStripe\\Versioned\\VersionedGridFieldItemRequest)"));
    }
    if !func.eq_ignore_ascii_case("doRestore") {
        return error_response(lam, r, 404, "Could not find a suitable form-action callback function");
    }
    match do_restore(lam, r, record, session) {
        Ok(()) => model_admin::item_response(
            lam,
            r,
            req,
            ItemResponse::Redirect { url: model_admin::link_for_model_tab(lam, tab), pjax_content: true },
            None,
        ),
        Err((code, msg)) => error_response(lam, r, code, &msg),
    }
}

/// The methods of an archived record's class RestoreAction calls (the class's HistoryRecord)
struct RestoreMethods<'a> {
    record: &'a ArchivedRecord,
    engine: &'a Engine,
}

impl versioned::restore_action::RestoreItem for RestoreMethods<'_> {
    fn can_restore_to_draft(&self, _item: &DataObject) -> bool {
        self.record.can_restore_to_draft()
    }
    fn do_restore_to_stage(&self, _ds: &DataStore, archived: &mut DataObject) -> Result<Option<DataObject>, framework::orm::data_object::OrmError> {
        self.record.methods.restore_to_draft(&self.record.st, archived)
    }
    fn i18n_singular_name(&self, class: &str) -> String {
        self.record.methods.i18n_singular_name(self.engine, class)
    }
    fn cms_edit_link(&self, record: &DataObject) -> Option<String> {
        self.record.methods.cms_edit_link_in(&self.record.st, record)
    }
}

/// doRestore(): RestoreAction::restore() of the record, its message on the controller's EditForm
fn do_restore(lam: &Rc<LeftAndMain>, r: &Renderer, record: &ArchivedRecord, session: &mut Session) -> Result<(), (u16, String)> {
    use versioned::restore_action::RestoreAction;
    let methods = RestoreMethods { record, engine: r.engine };
    let message = RestoreAction::restore(&lam.st.store, &r.engine.i18n, &record.object, &methods).map_err(|e| (e.code, e.message))?;
    // `$controller->getEditForm()->sessionMessage($message['text'], $message['type'], CAST_HTML)`
    let key = "FormInfo.Form_EditForm.result";
    let mut result = session.get(key).and_then(|v| ValidationResult::parse(&v.to_php_string())).unwrap_or_default();
    result.add_field_message("", &message.text, message.ty, CAST_HTML);
    session.set(key, PhpValue::Str(result.serialize()));
    Ok(())
}
