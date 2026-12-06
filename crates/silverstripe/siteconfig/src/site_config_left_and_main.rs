//! `SilverStripe\SiteConfig\SiteConfigLeftAndMain` (siteconfig/code/SiteConfigLeftAndMain.php) – the Settings section:
//! SingleRecordAdmin over SiteConfig, its EditForm (SingleRecordAdmin::getEditForm()) and LeftAndMain::save() with
//! the many_many relations of the access fields (setByIDList()).
//!
//! Not ported: a new record when no SiteConfig row exists (allow_new_record; dev/build creates it), the schema
//! response of save().

use std::rc::Rc;

use admin::admin_controller::{AdminClass, AdminRequest, RequiredPermissionCodes};
use admin::single_record_admin::SINGLE_RECORD_ADMIN;
use framework::orm::DataStore;
use framework::view::requirements::Requirements;
use framework::view::value::Value;
use framework::view::Engine;

use crate::site_config::{SiteConfig, SiteConfigData, SiteConfigRecord, SiteConfigStore};

/// The PHP class name of SiteConfigLeftAndMain.
pub const SITE_CONFIG_LEFT_AND_MAIN: &str = "SilverStripe\\SiteConfig\\SiteConfigLeftAndMain";

/// The admin class of the Settings section (`admin/settings`).
pub static CLASS: AdminClass = AdminClass {
    class: SITE_CONFIG_LEFT_AND_MAIN,
    parent: SINGLE_RECORD_ADMIN,
    skip_permission_generation: true,
    url_segment: Some("settings"),
    menu_title: Some("Settings"),
    menu_priority: -1.0,
    menu_icon_class: Some("font-icon-cog"),
    required_permission_codes: RequiredPermissionCodes::Codes(&["EDIT_SITECONFIG"]),
    model_class: Some("SilverStripe\\SiteConfig\\SiteConfig"),
    init: Some(init),
    record_edit_form: Some(record_edit_form),
    form_submit: Some(form_submit),
    ..AdminClass::BASE
};

/// SiteConfigLeftAndMain::init(): parent::init(), then the JS required for some aspects of the access tab
/// (`class_exists(SiteTree::class)`: silverstripe/cms is installed)
fn init(_req: &AdminRequest, _engine: &Engine, r: &mut Requirements) {
    r.javascript("silverstripe/cms: client/dist/js/bundle.js");
}

/// LeftAndMain::SiteConfig(): SiteConfig::current_site_config() when the class exists
fn site_config(store: &DataStore) -> Value {
    Value::Obj(Rc::new(SiteConfigData(store.site_config())))
}

/// Register the Settings section and the SiteConfig provider of LeftAndMain
pub fn register() {
    framework::orm::data_object_schema::register_class(&crate::site_config::SPEC, &crate::site_config::HOOKS);
    admin::admin_controller::register(&CLASS);
    admin::left_and_main::set_site_config_provider(site_config);
    framework::security::permission::register_provider(site_config_permissions);
}

/// SiteConfig::providePermissions() (PermissionProvider)
pub fn site_config_permissions(e: &framework::view::Engine) -> Vec<framework::security::permission::PermissionDef> {
    SiteConfig::provide_permissions(&e.i18n)
}

/// SiteConfigLeftAndMain::getEditForm() (SingleRecordAdmin): the record's edit form with the tabs on the top row
pub fn record_edit_form(c: &Rc<admin::left_and_main::LeftAndMain>, r: &framework::view::render::Renderer) -> Option<Rc<framework::forms::form::Form>> {
    let record = SiteConfigRecord::load(c)?;
    let form = c.get_edit_form_for_record(&record, None, false, r);
    if form.fields().has_tab_set() {
        form.add_extra_class("cms-tabset");
        if let Ok(root) = form.fields().find_or_make_tab("Root", None) {
            root.borrow_mut().base_mut().template = Some("SilverStripe/Forms/CMSTabSet".into());
        }
    }
    Some(form)
}

/// The data of a posted form field as the many_many IDs (MultiSelectField::getValueArray())
pub fn posted_ids(field: &framework::forms::form_field::FieldRc) -> Vec<i64> {
    use framework::php_serialize::PhpValue;
    let value = field.borrow().get_value();
    match value {
        PhpValue::Array(items) => items.iter().map(|(_, v)| v.to_int()).collect(),
        PhpValue::Null => vec![],
        v if v.to_php_string().is_empty() => vec![],
        v => vec![v.to_int()],
    }
}

/// Form::httpSubmission() of the EditForm (`admin/settings/EditForm`), then its action: LeftAndMain::save()
fn form_submit(
    c: &Rc<admin::left_and_main::LeftAndMain>,
    action: &str,
    params: &[&str],
    r: &framework::view::render::Renderer,
    session: &mut framework::control::session::Session,
) -> Option<framework::control::Response> {
    use admin::admin_root_controller::error_response;
    use framework::forms::form_request_handler::FormRequestHandler;
    if !action.eq_ignore_ascii_case("editform") || params.len() > 1 {
        return None;
    }
    let form = record_edit_form(c, r)?;
    // LeftAndMain::getEditForm(): setValidationResponseCallback() – for an ajax request the negotiated response
    // with the validated form and the ValidationResult (the result is kept for the response built below)
    let failed: Rc<std::cell::RefCell<Option<framework::forms::validation::ValidationResult>>> = Rc::default();
    if c.st.is_ajax() {
        let keep = failed.clone();
        form.set_validation_response_callback(Some(Rc::new(move |result: &framework::forms::validation::ValidationResult| {
            *keep.borrow_mut() = Some(result.clone());
            Some(framework::control::Response { status: 200, headers: vec![], body: String::new() })
        })));
    }
    let handler = FormRequestHandler::new(form.clone());
    let sub = match handler.http_submission(&c.st.http, session, &r.engine.i18n, Some(r)) {
        Ok(sub) => sub,
        Err(_) if failed.borrow().is_some() => {
            let result = failed.borrow().clone().expect("the validation result");
            form.load_messages_from(&result);
            let html = form.for_template(r);
            let validation = format!(
                "<script type=\"application/json\">{{\"isValid\":{},\"messages\":{}}}</script>",
                result.is_valid(),
                result.get_messages().json_encode()
            );
            use framework::control::pjax_response_negotiator::{respond, Negotiated};
            use framework::json::Json;
            return Some(match respond(c.st.header("x-pjax"), c.st.is_ajax(), true, |f| match f {
                "CurrentForm" => Some(Json::Str(html.clone())),
                "ValidationResult" => Some(Json::Str(validation.clone())),
                _ => c.pjax_fragment(f, r),
            }) {
                Negotiated::Default => admin::admin_root_controller::html_response(200, admin::admin_root_controller::render_main(c, r, Default::default())),
                Negotiated::Json(body) => admin::admin_root_controller::json_response(200, body),
                Negotiated::Error(code, msg) => error_response(c, r, code, &msg),
            });
        }
        Err(res) if res.status >= 400 => return Some(error_response(c, r, res.status, &res.body)),
        Err(res) => return Some(res),
    };
    let func = sub.func_name.clone().unwrap_or_default();
    if !handler.check_access_action(&func) || !func.eq_ignore_ascii_case("save") {
        return Some(error_response(c, r, 404, "Could not find a suitable form-action callback function"));
    }
    let id = sub.vars.get("ID").map(|v| v.to_php_string()).unwrap_or_default();
    Some(match save(c, r, &form, &id, session) {
        Ok(res) => res,
        Err((code, msg)) => error_response(c, r, code, &msg),
    })
}

/// LeftAndMain::save(): saveInto() (the many_many relations with setByIDList()), write(), the negotiated
/// response with the X-Status "Saved."
fn save(
    c: &Rc<admin::left_and_main::LeftAndMain>,
    r: &framework::view::render::Renderer,
    form: &Rc<framework::forms::form::Form>,
    id: &str,
    session: &mut framework::control::session::Session,
) -> Result<framework::control::Response, (u16, String)> {
    use admin::left_and_main::EditFormRecord;
    use crate::site_config::{set_by_id_list, MANY_MANY};
    use framework::php_serialize::PhpValue;
    let store = &c.st.store;
    let n = PhpValue::str(id);
    // a new record (getNewItem()) is not ported
    if !(n.is_numeric() && n.to_int() > 0) {
        return Err((400, String::new()));
    }
    let record = SiteConfigRecord::by_id(c, n.to_int());
    if record.as_ref().is_some_and(|rec| !rec.can_edit()) {
        return Ok(admin::admin_root_controller::permission_failure(c, false, r.engine, session));
    }
    let Some(record) = record else { return Err((404, format!("Bad record ID #{}", n.to_int()))) };
    let mut obj = record.obj;
    let err = |e: framework::orm::data_object::OrmError| (500, e.message);
    // Form::saveInto($record, true)
    obj.invoke_with_extensions(store, "onBeforeFormSaveInto").map_err(err)?;
    for (name, field) in form.fields().saveable_fields() {
        if name == "ID" {
            continue;
        }
        if name == "ClassName" {
            // DataObject::setClassName(): an empty or unknown class is ignored
            let class = field.borrow().data_value().to_php_string();
            let class = class.trim();
            if !class.is_empty() && framework::orm::data_object_schema::DataObjectSchema::ancestry(class).iter().any(|c| c == crate::site_config::CLASS) {
                field.borrow().save_into(store, &mut obj).map_err(err)?;
            }
        } else if MANY_MANY.contains(&name.as_str()) {
            set_by_id_list(store, obj.id(), &name, &posted_ids(&field));
        } else {
            field.borrow().save_into(store, &mut obj).map_err(err)?;
        }
    }
    obj.invoke_with_extensions(store, "onAfterFormSaveInto").map_err(err)?;
    obj.write(store).map_err(err)?;
    // RecursivePublishableHandler::onAfterSave(): a record without Versioned is published recursively
    versioned::recursive_publishable::publish_recursive(store, &mut obj, &r.engine.i18n).map_err(err)?;
    c.record_id.set(Some(obj.id()));
    let message = r.engine.translate("SilverStripe\\Admin\\LeftAndMain.SAVEDUP", "Saved.");
    let mut res = admin::admin_root_controller::negotiate(c, r);
    res.headers.push(("x-status", framework::control::rawurlencode(&message)));
    Ok(res)
}
