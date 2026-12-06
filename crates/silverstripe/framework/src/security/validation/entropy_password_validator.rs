//! `SilverStripe\Security\Validation\EntropyPasswordValidator` – the password must reach a strength of
//! Symfony's PasswordStrength constraint (Member.password_validator).

use crate::forms::validation::{ValidationResult, TYPE_ERROR};
use crate::orm::DataStore;
use crate::security::validation::password_validator::PasswordValidator;

/// `EntropyPasswordValidator`: checks the password strength.
pub struct EntropyPasswordValidator;

/// EntropyPasswordValidator.password_strength (PasswordStrength::STRENGTH_MEDIUM)
pub const PASSWORD_STRENGTH: i64 = 2;

impl EntropyPasswordValidator {
    /// validate($password, $member): the PasswordStrength and NotBlank constraints, combined (AND)
    /// with PasswordValidator::validate() (the previous passwords)
    pub fn validate(ds: &DataStore, password: &str, member_id: i64) -> ValidationResult {
        let mut result = ValidationResult::new();
        if password.is_empty() {
            result.add_error("This value should not be blank.", TYPE_ERROR);
        } else if !Self::is_strong_enough(password) {
            result.add_error("The password strength is too low. Please use a stronger password.", TYPE_ERROR);
        }
        result.combine_and(&PasswordValidator::default().validate(ds, password, member_id));
        result
    }

    /// Symfony PasswordStrengthValidator::estimateStrength()
    pub fn estimate_strength(password: &str) -> u8 {
        let b = password.as_bytes();
        if b.is_empty() {
            return 0;
        }
        let mut counts = [0usize; 256];
        for &c in b {
            counts[c as usize] += 1;
        }
        let chars = counts.iter().filter(|c| **c > 0).count();
        let (mut control, mut digit, mut upper, mut lower, mut symbol, mut other) = (0, 0, 0, 0, 0, 0);
        for (chr, n) in counts.iter().enumerate() {
            if *n == 0 {
                continue;
            }
            match chr {
                c if c < 32 || c == 127 => control = 33,
                48..=57 => digit = 10,
                65..=90 => upper = 26,
                97..=122 => lower = 26,
                c if c >= 128 => other = 128,
                _ => symbol = 33,
            }
        }
        let pool = (lower + upper + digit + symbol + control + other) as f64;
        let entropy = chars as f64 * pool.log2() + (b.len() - chars) as f64 * (chars as f64).log2();
        match entropy {
            e if e >= 120.0 => 4,
            e if e >= 100.0 => 3,
            e if e >= 80.0 => 2,
            e if e >= 60.0 => 1,
            _ => 0,
        }
    }

    /// validate(): strong enough
    pub fn is_strong_enough(password: &str) -> bool {
        i64::from(Self::estimate_strength(password)) >= PASSWORD_STRENGTH
    }
}
