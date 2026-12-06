//! `SilverStripe\Admin\SudoModeController` (admin/code/SudoModeController.php) – re-entering the password for sudo mode.

use framework::json::Json;

use crate::admin_controller::{AdminClass, AdminRequest, RequiredPermissionCodes, ADMIN_CONTROLLER};

/// The PHP class name of SudoModeController.
pub const SUDO_MODE_CONTROLLER: &str = "SilverStripe\\Admin\\SudoModeController";

/// SudoModeController.help_link
pub const HELP_LINK: &str = "https://userhelp.silverstripe.org/en/6/managing_your_website/logging_in/#sudo-mode";

pub use framework::security::sudo_mode::sudo_mode_service::{lifetime_minutes, SUDO_MODE_SESSION_KEY};

/// The admin class (CMS section) definition.
pub static CLASS: AdminClass = AdminClass {
    class: SUDO_MODE_CONTROLLER,
    parent: ADMIN_CONTROLLER,
    url_segment: Some("sudomode"),
    required_permission_codes: RequiredPermissionCodes::Disabled,
    allowed_actions: &["check", "activate"],
    client_config: Some(client_config),
    action: Some(action),
    ..AdminClass::BASE
};

/// SudoModeService::check(): activated within the lifetime
pub fn check(last_activated: Option<i64>, now: i64) -> bool {
    framework::security::sudo_mode::sudo_mode_service::SudoModeService::check_timestamp(last_activated, now)
}

/// SudoModeController::getClientConfig()
fn client_config(class: &'static AdminClass, req: &AdminRequest, config: &mut Json) {
    config.merge_recursive(Json::Map(vec![
        ("endpoints".into(), Json::Map(vec![("activate".into(), Json::str(class.link("activate")))])),
        ("sudoModeActive".into(), Json::Bool(req.sudo_mode_active)),
        ("helpLink".into(), Json::str(HELP_LINK)),
    ]));
}

/// SudoModeController::check() / activate()
fn action(lam: &std::rc::Rc<crate::left_and_main::LeftAndMain>, action: &str, _params: &[&str], r: &framework::view::render::Renderer) -> Option<framework::control::Response> {
    let st = &lam.st;
    let e = r.engine;
    let json = |body: Json, code: u16| framework::control::Response {
        status: code,
        headers: vec![("content-type", "application/json".into())],
        body: body.encode(),
    };
    match action.to_ascii_lowercase().as_str() {
        "check" => Some(json(Json::Map(vec![("active".into(), Json::Bool(st.sudo_mode_active))]), 200)),
        "activate" => {
            if !st.http.method.eq_ignore_ascii_case("POST") {
                return Some(crate::admin_root_controller::plain_error(405, ""));
            }
            // SecurityToken::checkRequest(): the X-Securityid header or the SecurityID request var
            let token = st.header("x-securityid").map(|s| s.to_string()).or_else(|| st.http.request_var("SecurityID"));
            if st.security_id.is_empty() || token.as_deref() != Some(st.security_id.as_str()) {
                let msg = e.translate(&format!("{SUDO_MODE_CONTROLLER}.TIMEOUT"), "Session timed out, please refresh and try again.");
                return Some(json(Json::Map(vec![("message".into(), Json::Str(msg))]), 403));
            }
            // checkPassword(): a truthy posted Password valid for the current member
            let password = st.http.post_var("Password").filter(|p| !p.is_empty() && p != "0");
            let valid = match (&password, &st.member) {
                (Some(p), Some(m)) => framework::security::check_password(&st.store, m, p),
                _ => false,
            };
            if !valid {
                let msg = e.translate(&format!("{SUDO_MODE_CONTROLLER}.INVALID"), "Incorrect password");
                return Some(json(Json::Map(vec![("message".into(), Json::Str(msg))]), 401));
            }
            // SudoModeService::activate()
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
            lam.session_writes.borrow_mut().push((SUDO_MODE_SESSION_KEY.to_string(), framework::php_serialize::PhpValue::Int(now)));
            Some(json(Json::List(vec![]), 200))
        }
        _ => None,
    }
}
