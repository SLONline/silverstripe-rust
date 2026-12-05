//! `Egulias\EmailValidator\Result`

pub mod invalid_email;
pub mod multiple_errors;
pub mod reason;
pub mod result;
pub mod spoof_email;
pub mod valid_email;

pub use invalid_email::InvalidEmail;
pub use result::EmailResult;
pub use valid_email::ValidEmail;
