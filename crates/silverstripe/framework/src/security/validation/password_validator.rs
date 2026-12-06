//! `SilverStripe\Security\Validation\PasswordValidator` – the base of the password validators: a
//! password must not be one of the member's last `historic_count` passwords.

use crate::forms::validation::ValidationResult;
use crate::orm::DataStore;
use crate::security::member_password::MemberPassword;

/// PasswordValidator.historic_count
pub fn historic_count() -> i64 {
    crate::core::config::config::Config::for_class("SilverStripe\\Security\\Validation\\PasswordValidator").get_int("historic_count").unwrap_or(0)
}

#[derive(Clone, Debug, Default)]
/// `PasswordValidator`: the base password validator (historic password reuse check).
pub struct PasswordValidator {
    /// setHistoricCount(); None = the configured historic_count
    pub historical_password_count: Option<i64>,
}

impl PasswordValidator {
    /// getHistoricCount()
    pub fn get_historic_count(&self) -> i64 {
        self.historical_password_count.unwrap_or(historic_count())
    }

    /// setHistoricCount()
    pub fn set_historic_count(&mut self, count: i64) -> &mut Self {
        self.historical_password_count = Some(count);
        self
    }

    /// validate($password, $member): the PREVIOUS_PASSWORD error when one of the member's last
    /// `historic_count` MemberPassword records (newest first) matches
    pub fn validate(&self, ds: &DataStore, password: &str, member_id: i64) -> ValidationResult {
        let mut result = ValidationResult::new();
        let historic_count = self.get_historic_count();
        if historic_count > 0 && self.used_before(ds, password, member_id, historic_count) {
            result.add_error("You've already used that password in the past, please choose a new password", "bad");
        }
        result
    }

    /// `MemberPassword::get()->where(MemberID)->sort(Created DESC, ID DESC)->limit($historicCount)`, any checkPassword()
    fn used_before(&self, ds: &DataStore, password: &str, member_id: i64, historic_count: i64) -> bool {
        MemberPassword::previous_passwords(ds, member_id, historic_count as usize).iter().any(|p| MemberPassword::check_password(p, password))
    }
}
