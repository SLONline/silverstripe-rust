//! `SilverStripe\Security\Validation\RulesPasswordValidator` – a minimum length and a minimum number of
//! character-class tests (lowercase, uppercase, digits, punctuation) a password has to pass, on top of
//! PasswordValidator's previous-password check.

use crate::forms::validation::ValidationResult;
use crate::i18n::i18n::I18n;
use crate::orm::DataStore;
use crate::php_regex::php_regex;
use crate::security::validation::password_validator::PasswordValidator;

/// PHP class name `SilverStripe\Security\Validation\RulesPasswordValidator`.
pub const RULES_PASSWORD_VALIDATOR: &str = "SilverStripe\\Security\\Validation\\RulesPasswordValidator";

/// RulesPasswordValidator.character_strength_tests defaults
const CHARACTER_STRENGTH_TESTS: &[(&str, &str)] =
    &[("lowercase", "/[a-z]/"), ("uppercase", "/[A-Z]/"), ("digits", "/[0-9]/"), ("punctuation", "/[^A-Za-z0-9]/")];

#[derive(Clone, Debug, Default)]
/// `RulesPasswordValidator`: length, character-class and history rules.
pub struct RulesPasswordValidator {
    /// The base PasswordValidator.
    pub parent: PasswordValidator,
    /// setMinLength(); None = config min_length
    pub min_length: Option<i64>,
    /// setMinTestScore(); None = config min_test_score
    pub min_score: Option<i64>,
    /// setTestNames(); None = the names of the configured tests with a pattern
    pub test_names: Option<Vec<String>>,
}

fn config() -> crate::core::config::config_for_class::ConfigForClass {
    crate::core::config::config::Config::for_class(RULES_PASSWORD_VALIDATOR)
}

impl RulesPasswordValidator {
    /// A validator with the configured rules.
    pub fn new() -> Self {
        Self::default()
    }

    /// getMinLength()
    pub fn get_min_length(&self) -> i64 {
        self.min_length.unwrap_or_else(|| config().get_int("min_length").unwrap_or(8))
    }

    /// setMinLength()
    pub fn set_min_length(&mut self, min_length: i64) -> &mut Self {
        self.min_length = Some(min_length);
        self
    }

    /// getMinTestScore()
    pub fn get_min_test_score(&self) -> i64 {
        self.min_score.unwrap_or_else(|| config().get_int("min_test_score").unwrap_or(0))
    }

    /// setMinTestScore()
    pub fn set_min_test_score(&mut self, min_score: i64) -> &mut Self {
        self.min_score = Some(min_score);
        self
    }

    /// getTests(): character_strength_tests
    pub fn get_tests(&self) -> Vec<(String, String)> {
        if config().isset("character_strength_tests") {
            return config().get_string_map("character_strength_tests");
        }
        CHARACTER_STRENGTH_TESTS.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    /// getTestNames(): `array_keys(array_filter($this->getTests()))`
    pub fn get_test_names(&self) -> Vec<String> {
        match &self.test_names {
            Some(n) => n.clone(),
            None => self.get_tests().into_iter().filter(|(_, v)| !v.is_empty() && v != "0").map(|(k, _)| k).collect(),
        }
    }

    /// setTestNames()
    pub fn set_test_names(&mut self, names: Vec<String>) -> &mut Self {
        self.test_names = Some(names);
        self
    }

    /// validate($password, $member)
    pub fn validate(&self, ds: &DataStore, password: &str, member_id: i64) -> ValidationResult {
        let mut valid = self.validate_rules(password);
        valid.combine_and(&self.parent.validate(ds, password, member_id));
        valid
    }

    /// the length and strength rules of validate(), before PasswordValidator::validate()
    pub fn validate_rules(&self, password: &str) -> ValidationResult {
        let mut valid = ValidationResult::new();
        let min_length = self.get_min_length();
        // strlen(): bytes
        if min_length != 0 && (password.len() as i64) < min_length {
            let error = I18n::t(
                &format!("{RULES_PASSWORD_VALIDATOR}.TOOSHORT"),
                Some("Password is too short, it must be {minimum} or more characters long"),
                &[("minimum", min_length.to_string())],
            );
            valid.add_error(&error, "bad");
        }
        let min_test_score = self.get_min_test_score();
        if min_test_score != 0 {
            let names = self.get_test_names();
            let tests = self.get_tests();
            let mut missed = Vec::new();
            for name in &names {
                let pattern = tests.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str()).unwrap_or("");
                // preg_match('') fails (false), as a miss
                if php_regex(pattern).is_some_and(|re| re.is_match(password)) {
                    continue;
                }
                missed.push(I18n::t(&format!("{RULES_PASSWORD_VALIDATOR}.STRENGTHTEST{}", name.to_uppercase()), Some(name), &[]));
            }
            let score = names.len() as i64 - missed.len() as i64;
            if !missed.is_empty() && score < min_test_score {
                let error = I18n::t(
                    &format!("{RULES_PASSWORD_VALIDATOR}.LOWCHARSTRENGTH"),
                    Some("Please increase password strength by adding some of the following characters: {chars}"),
                    &[("chars", missed.join(", "))],
                );
                valid.add_error(&error, "bad");
            }
        }
        valid
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn messages(v: &RulesPasswordValidator, p: &str) -> Vec<String> {
        v.validate_rules(p).messages.iter().map(|m| m.message.clone()).collect()
    }

    /// outputs of the PHP class with the same settings
    #[test]
    fn rules_match_php() {
        let mut v = RulesPasswordValidator::new();
        assert_eq!(messages(&v, "abc"), vec!["Password is too short, it must be 8 or more characters long"]);
        assert!(messages(&v, "abcdefgh").is_empty());
        v.set_min_test_score(3);
        assert_eq!(
            messages(&v, "abcdefgh"),
            vec!["Please increase password strength by adding some of the following characters: uppercase, digits, punctuation"]
        );
        assert!(messages(&v, "abcdefG1").is_empty());
        v.set_test_names(vec!["digits".into(), "punctuation".into()]).set_min_length(0);
        assert_eq!(messages(&v, "a!"), vec!["Please increase password strength by adding some of the following characters: digits"]);
    }
}
