//! `Egulias\EmailValidator\Validation\Extra\SpoofCheckValidation` – a SpoofEmail when intl's Spoofchecker
//! (SINGLE_SCRIPT) finds the address suspicious

use super::spoofchecker::{Spoofchecker, SINGLE_SCRIPT};
use crate::email_lexer::EmailLexer;
use crate::result::{spoof_email, InvalidEmail};
use crate::validation::EmailValidation;
use crate::warning::Warning;

/// `SpoofCheckValidation`.
#[derive(Default)]
pub struct SpoofCheckValidation {
    error: Option<InvalidEmail>,
}

impl SpoofCheckValidation {
    /// __construct(): the intl extension is there
    pub fn new() -> SpoofCheckValidation {
        SpoofCheckValidation::default()
    }
}

impl EmailValidation for SpoofCheckValidation {
    fn is_valid(&mut self, email: &str, _email_lexer: &mut EmailLexer) -> bool {
        let mut checker = Spoofchecker::new();
        checker.set_checks(SINGLE_SCRIPT);
        if checker.is_suspicious(email) {
            self.error = Some(spoof_email::new());
        }
        self.error.is_none()
    }

    fn get_error(&self) -> Option<InvalidEmail> {
        self.error.clone()
    }

    fn get_warnings(&self) -> Vec<Warning> {
        vec![]
    }
}
