//! `SilverStripe\Reports\ExternalLinks\Controllers\CMSExternalLinksController` – the job status and start
//! endpoints of the broken external links report

use std::rc::Rc;

use admin::admin_controller::{AdminClass, RequiredPermissionCodes, ADMIN_CONTROLLER};
use admin::left_and_main::LeftAndMain;
use framework::control::Response;
use framework::json::Json;
use framework::orm::db;
use framework::poly_execution::poly_output::{Format, PolyOutput, Verbosity};
use framework::view::render::Renderer;

use crate::external_links::model::broken_external_page_track_status::BrokenExternalPageTrackStatus;
use crate::external_links::tasks::check_external_links_task::CheckExternalLinksTask;
use crate::external_links::tasks::curl_link_checker::CurlLinkChecker;

/// The PHP class name of CMSExternalLinksController.
pub const CMS_EXTERNAL_LINKS_CONTROLLER: &str = "SilverStripe\\Reports\\ExternalLinks\\Controllers\\CMSExternalLinksController";

/// The admin class (CMS section) definition.
pub static CLASS: AdminClass = AdminClass {
    class: CMS_EXTERNAL_LINKS_CONTROLLER,
    parent: ADMIN_CONTROLLER,
    url_segment: Some("externallinks"),
    required_permission_codes: RequiredPermissionCodes::Codes(&["CMS_ACCESS_CMSMain"]),
    allowed_actions: &["getJobStatus", "start"],
    action: Some(action),
    ..AdminClass::BASE
};

/// AdminController::jsonSuccess()
fn json_success(code: u16, data: Json, echoed: String) -> Response {
    // CanonicalURLMiddleware adds `Vary`, HTTPCacheControlMiddleware the no-cache header
    let mut res = admin::admin_root_controller::json_response(code, data.encode_unescaped());
    res.body = echoed + &res.body;
    res
}

fn action(lam: &Rc<LeftAndMain>, action: &str, _params: &[&str], _r: &Renderer) -> Option<Response> {
    let ds = &lam.st.store;
    match action.to_ascii_lowercase().as_str() {
        // getJobStatus(): the latest track
        "getjobstatus" => {
            let track = BrokenExternalPageTrackStatus::get_latest(ds).ok().flatten();
            let data = match track {
                Some(track) => Json::Map(vec![
                    ("TrackID".into(), Json::Int(track.id())),
                    ("Status".into(), Json::Str(track.get_str("Status"))),
                    ("Completed".into(), Json::Int(BrokenExternalPageTrackStatus::get_completed_pages(ds, &track).unwrap_or(0))),
                    ("Total".into(), Json::Int(BrokenExternalPageTrackStatus::get_total_pages(ds, &track).unwrap_or(0))),
                ]),
                None => Json::List(vec![]),
            };
            let mut res = json_success(200, data, String::new());
            res.headers.insert(1, ("x-content-type-options", "nosniff".into()));
            Some(res)
        }
        // start(): a new check unless one is running; without queuedjobs the task runs in the request, its
        // output echoed before the response
        "start" => {
            let status = BrokenExternalPageTrackStatus::get_latest(ds).ok().flatten();
            if status.is_some_and(|s| s.get_str("Status") == "Running") {
                return Some(json_success(200, Json::List(vec![]), String::new()));
            }
            let (_, echoed) = db::capture(|| {
                let mut output = PolyOutput::new(Format::Html, Verbosity::Normal, false);
                let _ = CheckExternalLinksTask.run_links_check(ds, &CurlLinkChecker::default(), &mut output, None);
            });
            Some(json_success(200, Json::List(vec![]), echoed))
        }
        _ => None,
    }
}
