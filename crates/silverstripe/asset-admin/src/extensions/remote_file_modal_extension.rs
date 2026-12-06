//! `SilverStripe\AssetAdmin\Extensions\RemoteFileModalExtension` – the "Insert media from URL" forms of
//! ModalController: `remoteCreateForm`, `remoteEditForm` (the `embedurl` request var) and their schema
//! (`schema/remoteCreateForm`, `remoteEditFormSchema` with the URL's error as a 500 schema response).

use std::rc::Rc;

use admin::left_and_main::LeftAndMain;
use admin::modal_controller::{self, ModalExtension};
use framework::control::Response;
use framework::forms::form::{Form, SecurityToken};
use framework::forms::validation::{ValidationResult, TYPE_ERROR};
use framework::view::render::Renderer;

use crate::exceptions::InvalidRemoteUrlException;
use crate::forms::remote_file_form_factory::{self, RemoteContext};

/// The PHP class name of RemoteFileModalExtension.
pub const CLASS: &str = "SilverStripe\\AssetAdmin\\Extensions\\RemoteFileModalExtension";

/// The `remoteCreateForm` and `remoteEditForm` modal forms of the extension.
pub static EXTENSION: ModalExtension = ModalExtension { forms: &["remoteCreateForm", "remoteEditForm"], form, action };

fn get_form(lam: &Rc<LeftAndMain>, name: &str, context: &RemoteContext, r: &Renderer) -> Result<Option<Rc<Form>>, InvalidRemoteUrlException> {
    let link = modal_controller::CLASS.link(name);
    remote_file_form_factory::get_form(r.engine, &link, name, &lam.st.security_id, context)
}

/// remoteEditForm(): the edit form of the `embedurl` request var
fn remote_edit_form(lam: &Rc<LeftAndMain>, r: &Renderer) -> Result<Option<Rc<Form>>, InvalidRemoteUrlException> {
    let url = lam.st.get_var("embedurl");
    get_form(lam, "remoteEditForm", &RemoteContext { type_: "edit", url: url.as_deref() }, r)
}

/// remoteCreateForm() / remoteEditForm() for FormSchemaController::schema(); an exception of the edit form is
/// an empty form (PHP: an uncaught exception)
fn form(lam: &Rc<LeftAndMain>, name: &str, r: &Renderer) -> Rc<Form> {
    let form = if name.eq_ignore_ascii_case("remoteCreateForm") {
        get_form(lam, "remoteCreateForm", &RemoteContext { type_: "create", url: None }, r)
    } else {
        remote_edit_form(lam, r)
    };
    form.ok().flatten().unwrap_or_else(|| Form::new(&[], name, None, None, None, None))
}

/// remoteEditFormSchema()
fn action(lam: &Rc<LeftAndMain>, action: &str, _params: &[&str], r: &Renderer) -> Option<Response> {
    if !action.eq_ignore_ascii_case("remoteEditFormSchema") {
        return None;
    }
    let st = &lam.st;
    let schema_id = st.req.url.trim_start_matches('/').to_string();
    let header = st.header("x-formschema-request");
    Some(match remote_edit_form(lam, r) {
        Ok(form) => admin::form_schema_controller::get_schema_response(&schema_id, header, form.as_deref(), None, vec![]),
        Err(e) => {
            let mut errors = ValidationResult::new();
            errors.add_error(&e.message, TYPE_ERROR);
            let token = SecurityToken { name: "SecurityID".into(), value: st.security_id.clone() };
            let form = Form::new(&[], "Form", None, None, None, Some(token));
            let mut res = admin::form_schema_controller::get_schema_response(&schema_id, header, Some(&form), Some(&errors), vec![]);
            res.status = if e.code < 300 { 500 } else { e.code as u16 };
            // a form without a controller has no action (FormRequestHandler::Link() of a null controller)
            res.body = res.body.replace("\"action\":\"Form\"", "\"action\":null");
            res
        }
    })
}
