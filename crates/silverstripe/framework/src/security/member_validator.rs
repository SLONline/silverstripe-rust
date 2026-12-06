//! `SilverStripe\Security\Member_Validator` – the required FirstName and Email of a member, a unique Email and
//! the current admin keeping an admin group.
//!
//! The validator has no data store: the members (ID, Email) and the IDs of the groups granting ADMIN are read
//! when it is created. MySQL compares the Email filter case-insensitively.

use std::any::Any;
use std::rc::Rc;

use crate::forms::form::Form;
use crate::forms::validation::required_fields_validator::{RequiredFieldsValidator, REQUIRED_FIELDS_VALIDATOR};
use crate::forms::validation::validator::{Validator, ValidatorBase, VALIDATOR};
use crate::forms::validation::CAST_TEXT;
use crate::orm::DataStore;
use crate::php_serialize::PhpValue;
use crate::security::member::unique_identifier_field;
use crate::security::Member;
use crate::view::i18n::Translator;

/// PHP class name `SilverStripe\Security\Member_Validator`.
pub const MEMBER_VALIDATOR: &str = "SilverStripe\\Security\\Member_Validator";
const ANCESTRY: &[&str] = &[MEMBER_VALIDATOR, REQUIRED_FIELDS_VALIDATOR, VALIDATOR];

/// `Member_Validator`: the required fields and unique e-mail check of the member form.
pub struct MemberValidator {
    /// The parent RequiredFieldsValidator.
    pub required: RequiredFieldsValidator,
    /// `$this->forMember->ID` (setForMember() of Member::getValidator())
    pub for_member_id: i64,
    /// the record of the GridFieldDetailForm_ItemRequest controller of the form
    pub item_request_record_id: Option<i64>,
    /// `Security::getCurrentUser()`
    pub current_user: Option<Rc<Member>>,
    /// Member::get(): (ID, Email)
    members: Vec<(i64, String)>,
    /// Permission::get_groups_by_permission('ADMIN')
    admin_group_ids: Vec<i64>,
}

impl MemberValidator {
    /// Member::getValidator(): Member_Validator::create() (customRequired FirstName, Email) for the member
    pub fn new(ds: &DataStore, for_member_id: i64, item_request_record_id: Option<i64>) -> MemberValidator {
        let members = ds
            .prepared("SELECT \"ID\", \"Email\" FROM \"Member\"", &[])
            .unwrap_or_default()
            .iter()
            .map(|r| (r.first().map(|(_, v)| v.to_int()).unwrap_or(0), r.get(1).map(|(_, v)| v.to_php_string()).unwrap_or_default()))
            .collect();
        let admin_group_ids = crate::security::permission::Permission::get_groups_by_permission(ds, "ADMIN");
        MemberValidator {
            required: RequiredFieldsValidator::new(&["FirstName", "Email"]),
            for_member_id,
            item_request_record_id,
            current_user: ds.viewer.clone(),
            members,
            admin_group_ids,
        }
    }
}

impl Validator for MemberValidator {
    fn base(&self) -> &ValidatorBase {
        &self.required.validator
    }
    fn base_mut(&mut self) -> &mut ValidatorBase {
        &mut self.required.validator
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn class_ancestry(&self) -> &'static [&'static str] {
        ANCESTRY
    }
    fn field_is_required(&self, field_name: &str) -> bool {
        self.required.field_is_required(field_name)
    }

    /// Member_Validator::php()
    fn php(&mut self, form: &Form, data: &PhpValue, t: &Translator) -> bool {
        let mut valid = self.required.php(form, data, t);
        let mut id = data.get("ID").map(|v| v.to_int()).unwrap_or(0);
        if let Some(value) = data.get(&unique_identifier_field()) {
            // get the record when within GridField (Member editing page in CMS)
            if id == 0 {
                if let Some(record_id) = self.item_request_record_id {
                    id = record_id;
                }
            }
            // If there's no ID passed via controller or form-data, use the assigned member (if available)
            if id == 0 {
                id = self.for_member_id;
            }
            let value = value.to_php_string().to_lowercase();
            let exists = self.members.iter().any(|(mid, email)| email.to_lowercase() == value && (id == 0 || *mid != id));
            if exists {
                let message = t.t(
                    "SilverStripe\\Security\\Member.VALIDATIONMEMBEREXISTS",
                    "A member already exists with the same {identifier}",
                    &[("identifier", t.t("SilverStripe\\Security\\Member.EMAIL", "Email", &[]))],
                );
                self.required.validator.result.add_field_error_cast(&unique_identifier_field(), &message, "required", CAST_TEXT);
                valid = false;
            }
        }
        if let Some(current) = self.current_user.clone() {
            if id != 0 && id == current.id && current.has_permission(&["ADMIN"]) {
                let still_admin = match data.get("DirectGroups") {
                    Some(groups) if !groups.is_null() => {
                        let ids: Vec<i64> = if groups.is_array() { groups.values().iter().map(|v| v.to_int()).collect() } else { vec![groups.to_int()] };
                        self.admin_group_ids.iter().any(|g| ids.contains(g))
                    }
                    _ => false,
                };
                if !still_admin {
                    let message = t.t("SilverStripe\\Security\\Member.VALIDATIONADMINLOSTACCESS", "Cannot remove all admin groups from your profile", &[]);
                    self.required.validator.result.add_field_error_cast("DirectGroups", &message, "required", CAST_TEXT);
                    valid = false;
                }
            }
        }
        valid
    }
}
