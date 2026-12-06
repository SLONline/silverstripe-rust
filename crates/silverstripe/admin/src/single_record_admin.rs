//! `SilverStripe\Admin\SingleRecordAdmin` (admin/code/SingleRecordAdmin.php) – edits one record (e.g. SiteConfig, own profile).

use crate::admin_controller::AdminClass;
use crate::left_and_main::LEFT_AND_MAIN;

/// The PHP class name of SingleRecordAdmin.
pub const SINGLE_RECORD_ADMIN: &str = "SilverStripe\\Admin\\SingleRecordAdmin";

/// The admin class (CMS section) definition.
pub static CLASS: AdminClass = AdminClass {
    class: SINGLE_RECORD_ADMIN,
    parent: LEFT_AND_MAIN,
    is_abstract: true,
    ..AdminClass::BASE
};
