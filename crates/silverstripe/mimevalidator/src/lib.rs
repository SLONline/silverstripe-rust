//! silverstripe/mimevalidator – checks that an uploaded file's extension matches its detected MIME type.

pub mod config;
pub mod finfo;
pub mod mime_upload_validator;
pub mod mime_upload_validator_exception;

pub use mime_upload_validator::MimeUploadValidator;
pub use mime_upload_validator_exception::MimeUploadValidatorException;
