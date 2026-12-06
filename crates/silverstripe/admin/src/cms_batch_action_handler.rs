//! `SilverStripe\Admin\CMSBatchActionHandler` – `LeftAndMain/batchactions/$BatchAction[/applicablepages|/confirmation]`.

use std::rc::Rc;

use framework::control::Response;
use framework::json::Json;
use framework::view::Engine;

use crate::admin_root_controller::{exception_response, plain_error};
use crate::cms_batch_action::CMSBatchAction;
use crate::left_and_main::LeftAndMain;

/// a registered action: its URL segment and the action
pub type RegisteredAction = (&'static str, &'static dyn CMSBatchAction);

/// handleRequest() for the URL parts after `batchactions` (`$BatchAction`, then the sub-action)
pub fn handle(lam: &Rc<LeftAndMain>, engine: &Engine, actions: &[RegisteredAction], parts: &[&str], token_ok: bool) -> Response {
    let st = &lam.st;
    let name = parts.first().copied().unwrap_or("");
    // actionByName(): an unknown action is an InvalidArgumentException
    let Some((_, action)) = actions.iter().find(|(seg, _)| *seg == name) else {
        return exception_response(st);
    };
    let ids = clean_ids(st.http.request_var("csvIDs").as_deref().unwrap_or(""));
    match parts.get(1).map(|s| s.to_ascii_lowercase()).as_deref() {
        // handleApplicablePages()
        Some("applicablepages") => {
            let applicable = if ids.is_empty() { vec![] } else { action.applicable_pages(lam, &ids) };
            json_response(Json::List(applicable.into_iter().map(Json::Int).collect()).encode())
        }
        // handleConfirmation(): `$actionHandler->hasMethod()` – CMSBatchAction is not Extensible, so PHP
        // fails with an Error (call to an undefined method)
        Some("confirmation") => exception_response(st),
        Some(_) => plain_error(404, ""),
        // handleBatchAction()
        None => {
            // This method can't be called without ajax
            if !st.is_ajax() {
                return framework::forms::form_request_handler::redirect_back(&st.http);
            }
            // Protect against CSRF on destructive action
            if !token_ok {
                return plain_error(400, "There has been an error");
            }
            // Filter ids by those which are applicable to this action
            let ids = action.applicable_pages(lam, &ids);
            action.run(lam, engine, &ids)
        }
    }
}

fn json_response(body: String) -> Response {
    Response { status: 200, headers: vec![("content-type", "application/json".into())], body }
}

/// cleanIDs(): the non-zero integers of a comma separated list
pub fn clean_ids(csv: &str) -> Vec<i64> {
    csv.trim()
        .split(',')
        .map(|s| framework::php_serialize::PhpValue::str(s.trim_matches(' ')).to_int())
        .filter(|i| *i != 0)
        .collect()
}
