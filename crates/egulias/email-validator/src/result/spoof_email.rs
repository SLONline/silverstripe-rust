//! `Egulias\EmailValidator\Result\SpoofEmail` – the InvalidEmail of SpoofCheckValidation (reason
//! SpoofEmail, no token)

use super::invalid_email::InvalidEmail;

/// new SpoofEmail()
pub fn new() -> InvalidEmail {
    InvalidEmail::new_spoof_email()
}
