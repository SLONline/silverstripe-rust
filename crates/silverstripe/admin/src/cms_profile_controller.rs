//! `SilverStripe\Admin\CMSProfileController` (admin/code/CMSProfileController.php) – "My Profile": the current member's CMS fields in
//! SingleRecordAdmin's edit form.
//!
//! save() is LeftAndMain::save() of the posted member ID (the Member's ItemEditForm field savers).

use std::cell::RefCell;
use std::rc::Rc;

use framework::control::pjax_response_negotiator::{respond, Negotiated};
use framework::control::session::Session;
use framework::control::Response;
use framework::forms::form::Form;
use framework::forms::form_request_handler::FormRequestHandler;
use framework::forms::grid_field::grid_field_detail_form_item_request::on_after_save;
use framework::forms::validation::ValidationResult;
use framework::json::Json;
use framework::orm::data_object::{DataObject, OrmError};
use framework::security::member_cms_fields::CLASS as MEMBER_CLASS;

use framework::forms::field_list::FieldList;
use framework::forms::form_field::rc;
use framework::forms::grid_field::grid_field_detail_form_item_request::DetailRecord;
use framework::forms::hidden_field::HiddenField;
use framework::php_serialize::PhpValue;
use framework::security::member_cms_fields::MemberRecord;
use framework::view::render::Renderer;

use crate::admin_controller::{AdminClass, RequiredPermissionCodes};
use crate::admin_root_controller::{error_response, exception_response, html_response, json_response, negotiate, permission_failure, render_main};
use crate::left_and_main::{EditFormRecord, LeftAndMain};
use crate::single_record_admin::SINGLE_RECORD_ADMIN;

/// The PHP class name of CMSProfileController.
pub const CMS_PROFILE_CONTROLLER: &str = "SilverStripe\\Admin\\CMSProfileController";

/// The admin class (CMS section) definition.
pub static CLASS: AdminClass = AdminClass {
    class: CMS_PROFILE_CONTROLLER,
    parent: SINGLE_RECORD_ADMIN,
    skip_permission_generation: true,
    url_segment: Some("myprofile"),
    menu_title: Some("My Profile"),
    required_permission_codes: RequiredPermissionCodes::Codes(&["CMS_ACCESS"]),
    model_class: Some("SilverStripe\\Security\\Member"),
    ignore_menuitem: true,
    record_edit_form: Some(record_edit_form),
    form_submit: Some(form_submit),
    ..AdminClass::BASE
};

/// The current member as the edit form's record
struct ProfileRecord<'a> {
    lam: &'a LeftAndMain,
    member: MemberRecord,
}

impl EditFormRecord for ProfileRecord<'_> {
    fn id(&self) -> i64 {
        DetailRecord::id(&self.member)
    }
    fn can_view(&self) -> bool {
        self.member.can_view(self.lam.st.member.as_deref())
    }
    fn can_edit(&self) -> bool {
        self.member.can_edit(self.lam.st.member.as_deref())
    }
    fn can_delete(&self) -> bool {
        self.member.can_delete(self.lam.st.member.as_deref())
    }
    fn get_cms_fields(&self, r: &Renderer) -> FieldList {
        self.member.cms_fields(r.engine, &self.lam.st.store, self.lam.st.member.as_deref())
    }
    fn get_cms_actions(&self, _r: &Renderer) -> FieldList {
        FieldList::new(vec![])
    }
    /// Form::loadDataFrom($record): the values are loaded by getCMSFields()
    fn load_data(&self) -> PhpValue {
        PhpValue::assoc(vec![("ClassName", PhpValue::str(framework::security::member_cms_fields::CLASS)), ("ID", PhpValue::Int(DetailRecord::id(&self.member)))])
    }
    fn cms_composite_validator(&self) -> Option<Box<dyn framework::forms::validation::validator::Validator>> {
        Some(DetailRecord::cms_composite_validator(&self.member, &self.lam.st.store))
    }
    fn require_sudo_mode(&self) -> bool {
        DetailRecord::require_sudo_mode(&self.member)
    }
}

/// CMSProfileController::getEditForm(): SingleRecordAdmin::getEditForm() of the current member (init():
/// setCurrentRecordID()) with an ID field, and a second ID field of the current user
fn record_edit_form(c: &Rc<LeftAndMain>, r: &Renderer) -> Option<Rc<framework::forms::form::Form>> {
    let current = c.st.member.clone()?;
    // init(): setCurrentRecordID() of the current user, save(): of the saved record
    let member = MemberRecord::load(&c.st.store, c.record_id.get().unwrap_or(current.id))?;
    let record = ProfileRecord { lam: c, member };
    // SingleRecordAdmin::getEditForm(): the record's getCMSFields() with an ID field
    let fields = record.get_cms_fields(r);
    if fields.data_field_by_name("ID").is_none() {
        fields.push(rc(HiddenField::new("ID", None, PhpValue::Null)));
    }
    let form = c.get_edit_form_for_record(&record, Some(fields), false, r);
    // Keep the tabs on the top row, rather than underneath
    if form.fields().has_tab_set() {
        form.add_extra_class("cms-tabset");
        if let Ok(root) = form.fields().find_or_make_tab("Root", None) {
            root.borrow_mut().base_mut().template = Some("SilverStripe/Forms/CMSTabSet".into());
        }
    }
    form.fields().push(rc(HiddenField::new("ID", None, PhpValue::Int(current.id))));
    Some(form)
}

/// Form::httpSubmission() of the EditForm (`admin/myprofile/EditForm`), then its action: save()
fn form_submit(c: &Rc<LeftAndMain>, action: &str, params: &[&str], r: &Renderer, session: &mut Session) -> Option<Response> {
    if !action.eq_ignore_ascii_case("editform") || params.len() > 1 {
        return None;
    }
    let form = record_edit_form(c, r)?;
    // LeftAndMain::getEditForm(): setValidationResponseCallback() – for an ajax request the negotiated response
    // with the validated form and the ValidationResult
    let failed: Rc<RefCell<Option<ValidationResult>>> = Rc::default();
    if c.st.is_ajax() {
        let keep = failed.clone();
        form.set_validation_response_callback(Some(Rc::new(move |result: &ValidationResult| {
            *keep.borrow_mut() = Some(result.clone());
            Some(Response { status: 200, headers: vec![], body: String::new() })
        })));
    }
    let validation_response = |result: &ValidationResult| -> Response {
        form.load_messages_from(result);
        let html = form.for_template(r);
        let validation = format!(
            "<script type=\"application/json\">{{\"isValid\":{},\"messages\":{}}}</script>",
            result.is_valid(),
            result.get_messages().json_encode()
        );
        match respond(c.st.header("x-pjax"), c.st.is_ajax(), true, |f| match f {
            "CurrentForm" => Some(Json::Str(html.clone())),
            "ValidationResult" => Some(Json::Str(validation.clone())),
            _ => c.pjax_fragment(f, r),
        }) {
            Negotiated::Default => html_response(200, render_main(c, r, Default::default())),
            Negotiated::Json(body) => json_response(200, body),
            Negotiated::Error(code, msg) => error_response(c, r, code, &msg),
        }
    };
    let handler = FormRequestHandler::new(form.clone());
    let sub = match handler.http_submission(&c.st.http, session, &r.engine.i18n, Some(r)) {
        Ok(sub) => sub,
        Err(_) if failed.borrow().is_some() => {
            let result = failed.borrow().clone().expect("the validation result");
            return Some(validation_response(&result));
        }
        Err(res) if res.status >= 400 => return Some(error_response(c, r, res.status, &res.body)),
        Err(res) => return Some(res),
    };
    let func = sub.func_name.clone().unwrap_or_default();
    if !handler.check_access_action(&func) || !func.eq_ignore_ascii_case("save") {
        return Some(error_response(c, r, 404, "Could not find a suitable form-action callback function"));
    }
    Some(match save(c, r, &form, &sub.vars, session) {
        Ok(res) => res,
        // FormRequestHandler: a ValidationException of the action
        Err(SaveError::Validation(result)) => {
            let res = handler.get_validation_error_response(&c.st.http, session, &result, Some(r));
            match failed.borrow().clone() {
                Some(result) => validation_response(&result),
                None if res.status >= 400 => error_response(c, r, res.status, &res.body),
                None => res,
            }
        }
        Err(SaveError::Http(code, msg)) => error_response(c, r, code, &msg),
        Err(SaveError::Orm) => exception_response(&c.st),
    })
}

enum SaveError {
    Http(u16, String),
    Validation(ValidationResult),
    Orm,
}

impl From<OrmError> for SaveError {
    fn from(e: OrmError) -> Self {
        match e.result {
            Some(result) if e.class == framework::orm::data_object::VALIDATION_EXCEPTION => SaveError::Validation(result),
            _ => SaveError::Orm,
        }
    }
}

/// CMSProfileController::save(): a positive ID, then LeftAndMain::save(); a changed Locale reloads the CMS
fn save(c: &Rc<LeftAndMain>, r: &Renderer, form: &Rc<Form>, data: &PhpValue, session: &mut Session) -> Result<Response, SaveError> {
    let store = &c.st.store;
    // Make sure the ID is a positive number
    let id = data.get("ID").cloned().unwrap_or(PhpValue::Null);
    let id_str = id.to_php_string();
    let is_digits = !id_str.is_empty() && id_str.bytes().all(|b| b.is_ascii_digit());
    if !(matches!(id, PhpValue::Int(_)) || is_digits) || id.to_int() < 1 {
        return Err(SaveError::Http(400, String::new()));
    }
    let id = id.to_int();
    // Get the current member locale so we can see if it changes
    let orig_locale = DataObject::get_by_id(store, MEMBER_CLASS, id)?.map(|m| m.get_field("Locale"));

    // LeftAndMain::save(): the existing record
    let record = MemberRecord::load(store, id);
    if record.as_ref().is_some_and(|m| !m.can_edit(c.st.member.as_deref())) {
        return Ok(permission_failure(c, true, r.engine, session));
    }
    let (Some(record), Some(mut obj)) = (record, DataObject::get_by_id(store, MEMBER_CLASS, id)?) else {
        return Err(SaveError::Http(404, format!("Bad record ID #{id}")));
    };
    // save form data into record
    obj.invoke_with_extensions(store, "onBeforeFormSaveInto")?;
    let mut class_name = None;
    for (name, field) in form.fields().saveable_fields() {
        if name == "ClassName" {
            class_name = Some(field);
        } else if name != "ID" {
            field.borrow().save_into(store, &mut obj)?;
        }
    }
    if let Some(f) = class_name {
        f.borrow().save_into(store, &mut obj)?;
    }
    obj.invoke_with_extensions(store, "onAfterFormSaveInto")?;
    obj.write(store)?;
    // `$record->Title` of a Member is its getTitle()
    if let Some(title) = DetailRecord::saved(&record, store, &obj).and_then(|m| m.title()) {
        obj.set_field("Title", PhpValue::Str(title));
    }
    on_after_save(store, &mut obj, &r.engine.i18n)?;
    c.record_id.set(Some(obj.id()));

    let message = r.engine.translate("SilverStripe\\Admin\\LeftAndMain.SAVEDUP", "Saved.");
    let mut res = negotiate(c, r);
    res.headers.push(("x-status", framework::control::rawurlencode(&message)));
    // If the member locale changes, reload the full CMS so localisation can kick in.
    if let Some(locale) = data.get("Locale") {
        if !orig_locale.unwrap_or(PhpValue::Null).loose_eq(locale) {
            res.headers.push(("x-reload", "1".into()));
            res.headers.push(("x-controllerurl", c.link("")));
        }
    }
    Ok(res)
}
