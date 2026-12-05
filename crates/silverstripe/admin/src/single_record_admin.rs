//! SingleRecordAdmin (admin/code/SingleRecordAdmin.php) – edits one record (e.g. SiteConfig, own profile).

use crate::admin_controller::AdminClass;
use crate::left_and_main::LEFT_AND_MAIN;

pub const SINGLE_RECORD_ADMIN: &str = "SilverStripe\\Admin\\SingleRecordAdmin";

pub static CLASS: AdminClass = AdminClass {
    class: SINGLE_RECORD_ADMIN,
    parent: LEFT_AND_MAIN,
    is_abstract: true,
    ..AdminClass::BASE
};
