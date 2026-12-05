//! `Egulias\EmailValidator\Validation`

pub mod dns_check_validation;
pub mod dns_get_record_wrapper;
pub mod dns_records;
pub mod email_validation;
pub mod exception;
pub mod extra;
pub mod message_id_validation;
pub mod multiple_validation_with_and;
pub mod no_rfc_warnings_validation;
pub mod rfc_validation;

pub use dns_check_validation::DNSCheckValidation;
pub use email_validation::EmailValidation;
pub use message_id_validation::MessageIDValidation;
pub use multiple_validation_with_and::MultipleValidationWithAnd;
pub use no_rfc_warnings_validation::NoRFCWarningsValidation;
pub use rfc_validation::RFCValidation;
