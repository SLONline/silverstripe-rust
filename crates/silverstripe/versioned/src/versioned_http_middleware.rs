//! `SilverStripe\Versioned\VersionedHTTPMiddleware` (versioned/src/VersionedHTTPMiddleware.php)

use framework::control::request::{set_cookie, HttpRequest};
use framework::security::Member;

use crate::versioned::{bypass_static_cache_cookie, can_choose_site_stage, reading_mode};
use framework::orm::versioned_archive::ArchiveMode;
use crate::Stage;

/// Result of the middleware: the stage to read, or `None` when the visitor may not choose it
/// (the caller answers with Security::permissionFailure()). Cookies to send are appended.
pub fn process(req: &HttpRequest, member: Option<&Member>, cookies: &mut Vec<String>) -> Option<(Stage, Option<ArchiveMode>)> {
    if !can_choose_site_stage(req, member) {
        return None;
    }
    let (stage, archive) = reading_mode(req);
    // Versioned::get_stage() is null in archive mode, which is not the live stage
    if let Some(v) = bypass_static_cache_cookie(req, if archive.is_some() { Stage::Draft } else { stage }) {
        cookies.push(set_cookie("bypassStaticCache", v, None, false));
    }
    Some((stage, archive))
}
