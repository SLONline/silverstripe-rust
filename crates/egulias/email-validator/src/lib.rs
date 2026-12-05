//! egulias/email-validator: the RFC 5321/5322 email address parser (`Egulias\EmailValidator`) with
//! its RFCValidation and NoRFCWarningsValidation. Files mirror the PHP classes; `Parser` (the PHP
//! class next to the `Parser\` namespace) is `parser_base.rs`.

pub mod email_lexer;
pub mod email_parser;
pub mod email_validator;
pub mod idn;
pub mod message_id_parser;
pub mod parser;
pub mod parser_base;
pub mod result;
pub mod validation;
pub mod warning;

pub use email_lexer::EmailLexer;
pub use email_validator::EmailValidator;
