//! The fieldLabels() overrides of the framework's own model classes (Member, Group, LoginAttempt,
//! PermissionRole), which the FormScaffolder titles its fields with.

use crate::view::Engine;

const SECURITY: &str = "SilverStripe\\Security\\";

/// `$labels[$name] = $label`
pub fn set(labels: &mut Vec<(String, String)>, name: &str, label: String) {
    match labels.iter_mut().find(|(n, _)| n == name) {
        Some(l) => l.1 = label,
        None => labels.push((name.to_string(), label)),
    }
}

/// `{class}::fieldLabels()` of a framework class, after parent::fieldLabels()
pub fn apply(class: &str, e: &Engine, labels: &mut Vec<(String, String)>) {
    let Some(short) = class.strip_prefix(SECURITY) else { return };
    let mut t = |name: &str, key: &str, default: &str| set(labels, name, e.translate(key, default));
    match short {
        "Member" => {
            let c = format!("{SECURITY}Member");
            t("FirstName", &format!("{c}.FIRSTNAME"), "First Name");
            t("Surname", &format!("{c}.SURNAME"), "Surname");
            t("Email", &format!("{c}.EMAIL"), "Email");
            t("Password", &format!("{c}.db_Password"), "Password");
            t("PasswordExpiry", &format!("{c}.db_PasswordExpiry"), "Password Expiry Date");
            t("LockedOutUntil", &format!("{c}.db_LockedOutUntil"), "Locked out until");
            t("Locale", &format!("{c}.db_Locale"), "Interface Locale");
            t("Groups", &format!("{c}.belongs_many_many_Groups"), "Groups");
        }
        "Group" => {
            let c = format!("{SECURITY}Group");
            t("Title", &format!("{c}.GROUPNAME"), "Group name");
            t("Description", &format!("{c}.Description"), "Description");
            t("Code", &format!("{c}.Code"), "Group Code");
            t("Locked", &format!("{c}.Locked"), "Locked?");
            t("Sort", &format!("{c}.Sort"), "Sort Order");
            t("Parent", &format!("{c}.Parent"), "Parent Group");
            t("Permissions", &format!("{c}.has_many_Permissions"), "Permissions");
            t("Members", &format!("{c}.many_many_Members"), "Members");
        }
        "LoginAttempt" => {
            let c = format!("{SECURITY}LoginAttempt");
            t("EmailHashed", &format!("{c}.EmailHashed"), "Email Address (hashed)");
            t("Status", &format!("{c}.Status"), "Status");
            t("IP", &format!("{c}.IP"), "IP Address");
        }
        "PermissionRole" => {
            let c = format!("{SECURITY}PermissionRole");
            t("Title", &format!("{c}.Title"), "Title");
            t("OnlyAdminCanApply", &format!("{c}.OnlyAdminCanApply"), "Only admin can apply");
        }
        _ => {}
    }
}
