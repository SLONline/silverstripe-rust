//! `SilverStripe\Reports\SecurityReport\Extensions\MemberReportExtension` – the Member getters of the
//! security report: LastLoggedIn, GroupsDescription, PermissionsDescription (subsites are not installed)

use framework::orm::data_list::DataList;
use framework::orm::DataStore;
use framework::php_serialize::PhpValue;
use framework::security::Member;
use framework::view::Engine;

/// The PHP class name of MemberReportExtension.
pub const CLASS: &str = "SilverStripe\\Reports\\SecurityReport\\Extensions\\MemberReportExtension";
const EXTENSION: &str = CLASS;
const LOGIN_ATTEMPT: &str = "SilverStripe\\Security\\LoginAttempt";

/// `casting` config
pub const CASTING: &[(&str, &str)] = &[("GroupsDescription", "Text"), ("PermissionsDescription", "Text")];

/// Permission::get_codes(true) names of the upper case codes (the lookup upper-cases the
/// member's codes, so the mixed case CMS_ACCESS_* codes are never found)
const PERMISSION_NAMES: &[(&str, &str, &str)] = &[
    ("ADMIN", "SilverStripe\\Security\\Permission.FULLADMINRIGHTS", "Full administrative rights"),
    ("EDIT_PERMISSIONS", "SilverStripe\\Admin\\SecurityAdmin.EDITPERMISSIONS", "Manage permissions for groups"),
    ("APPLY_ROLES", "SilverStripe\\Admin\\SecurityAdmin.APPLY_ROLES", "Apply roles to groups"),
    ("SITETREE_GRANT_ACCESS", "SilverStripe\\CMS\\Model\\SiteTree.PERMISSION_GRANTACCESS_DESCRIPTION", "Manage access rights for content"),
    ("SITETREE_VIEW_ALL", "SilverStripe\\CMS\\Model\\SiteTree.VIEW_ALL_DESCRIPTION", "View any page"),
    ("SITETREE_EDIT_ALL", "SilverStripe\\CMS\\Model\\SiteTree.EDIT_ALL_DESCRIPTION", "Edit any page"),
    ("SITETREE_REORGANISE", "SilverStripe\\CMS\\Model\\SiteTree.REORGANISE_DESCRIPTION", "Change site structure"),
    ("VIEW_DRAFT_CONTENT", "SilverStripe\\CMS\\Model\\SiteTree.VIEW_DRAFT_CONTENT", "View draft content"),
    ("EDIT_SITECONFIG", "SilverStripe\\SiteConfig\\SiteConfig.EDIT_PERMISSION", "Manage site configuration"),
    ("FILE_EDIT_ALL", "SilverStripe\\Assets\\File.EDIT_ALL_DESCRIPTION", "Edit any file"),
    ("BUILDTASK_CAN_RUN", "SilverStripe\\Dev\\TaskRunner.BUILDTASK_CAN_RUN_DESCRIPTION", "Can view and execute all /dev/tasks"),
    ("CAN_DEV_BUILD", "SilverStripe\\Dev\\Command\\DbBuild.CAN_DEV_BUILD_DESCRIPTION", "Can execute /dev/build"),
    ("CAN_DEV_CONFIG", "SilverStripe\\Dev\\Command\\ConfigDump.CAN_DEV_CONFIG_DESCRIPTION", "Can view /dev/config"),
    ("ALL_DEV_ADMIN", "SilverStripe\\Dev\\DevelopmentAdmin.ALL_DEV_ADMIN_DESCRIPTION", "Can view and execute all /dev endpoints"),
];

/// `MemberReportExtension` (Extension of Member).
pub struct MemberReportExtension;

impl MemberReportExtension {
    /// getLastLoggedIn(): the time of the member's last successful login attempt (ISO_DATETIME)
    pub fn get_last_logged_in(ds: &DataStore, member_id: i64, engine: &Engine) -> String {
        let last = DataList::create(LOGIN_ATTEMPT)
            .filter("MemberID", PhpValue::Int(member_id))
            .filter("Status", PhpValue::str("Success"))
            .sort("Created", "DESC")
            .first(ds)
            .ok()
            .flatten();
        match last {
            // DBDatetime::format(ISO_DATETIME) of the stored `Y-m-d H:i:s`
            Some(attempt) => attempt.get_field("Created").to_php_string(),
            None => engine.translate(&format!("{CLASS}.NEVER"), "Never"),
        }
    }

    /// getGroupsDescription()
    pub fn get_groups_description(ds: &DataStore, id: i64, engine: &Engine) -> String {
        let rows = ds
            .prepared(
                "SELECT `Group`.`Title` FROM `Group` INNER JOIN `Group_Members` ON `Group_Members`.`GroupID` = `Group`.`ID` WHERE `Group_Members`.`MemberID` = ? ORDER BY `Group`.`Sort` ASC",
                &[PhpValue::Int(id)],
            )
            .unwrap_or_default();
        let names: Vec<String> = rows.into_iter().map(|row| row.into_iter().next().and_then(|(_, v)| v.as_str().map(str::to_string)).unwrap_or_default()).collect();
        if names.is_empty() {
            return engine.translate(&format!("{EXTENSION}.NOGROUPS"), "Not in a Security Group");
        }
        let re = regex::Regex::new(r"</?[^>]>").unwrap();
        re.replace_all(&names.join(", "), "").into_owned()
    }

    /// getPermissionsDescription()
    pub fn get_permissions_description(member: Option<&Member>, engine: &Engine) -> String {
        let mut codes: Vec<String> = member.map(|m| m.codes.clone()).unwrap_or_default();
        codes.sort();
        codes.dedup();
        let names: Vec<String> = codes
            .iter()
            .filter_map(|c| {
                let c = c.to_uppercase();
                PERMISSION_NAMES.iter().find(|(code, _, _)| *code == c).map(|(_, k, d)| engine.translate(k, d))
            })
            .collect();
        if names.is_empty() {
            engine.translate(&format!("{EXTENSION}.NOPERMISSIONS"), "No Permissions")
        } else {
            names.join(", ")
        }
    }
}
