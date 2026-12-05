//! `Egulias\EmailValidator\Result\MultipleErrors` – an InvalidEmail of several reasons (keyed by code):
//! code 0, the first reason, every description on its own line. Its methods are on InvalidEmail
//! (`Kind::MultipleErrors`).

use super::invalid_email::InvalidEmail;

/// new MultipleErrors()
pub fn new() -> InvalidEmail {
    InvalidEmail::new_multiple_errors()
}
