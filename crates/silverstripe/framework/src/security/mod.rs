//! silverstripe/framework Security: Member, Group/Permission checks, authentication
//! (MemberAuthenticator + session-manager LoginSession), SecurityToken.

pub mod confirmation;
pub mod default_admin_service;
pub use default_admin_service::DEFAULT_ADMIN;
pub mod group;
/// Group::getCMSFields() and its record API by their former path
pub mod group_cms_fields {
    pub use super::group::{Group as GroupRecord, CLASS};
}
pub mod group_csv_bulk_loader;
pub mod permission_role;
pub mod permission_role_code;
/// PermissionRole::getCMSFields() and its record API by their former path
pub mod permission_role_cms_fields {
    pub use super::permission_role::{PermissionRole as PermissionRoleRecord, CLASS};
}
pub mod default_permission_checker;
pub mod identity_store;
pub mod inherited_permission_flusher;
pub mod inherited_permissions;
pub mod permission_checkable;
pub mod permission_checker;
pub mod permission_provider;
pub mod inherited_permissions_extension;
pub mod login;
pub mod security;
pub mod cms_security;
pub mod login_attempt;
pub mod login_form;
pub mod logout_form;
pub mod member_authenticator;
/// MemberAuthenticator::checkPassword()
pub fn check_password(store: &DataStore, member: &Member, password: &str) -> bool {
    member_authenticator::member_authenticator::MemberAuthenticator::check_password(store, member, password)
}
/// MemberAuthenticator::authenticate()
pub fn authenticate(store: &DataStore, email: &str, password: &str, req: &HttpRequest) -> Result<Member, String> {
    member_authenticator::member_authenticator::MemberAuthenticator::authenticate(store, email, password, req)
}
pub mod password_encryptor;
pub mod password_encryptor_blowfish;
pub mod password_encryptor_encryption_failed;
pub mod password_encryptor_not_found_exception;
pub mod password_encryptor_pbkdf2;
pub mod password_encryptor_php_hash;
pub mod random_generator;
pub mod validation;
/// The password helpers by their former paths (PasswordEncryptor, RandomGenerator, EntropyPasswordValidator)
pub mod password {
    use super::password_encryptor_blowfish::PasswordEncryptorBlowfish;
    pub use super::password_encryptor::encrypt;
    pub use super::password_encryptor_blowfish::COST as BLOWFISH_COST;
    pub use super::validation::entropy_password_validator::PASSWORD_STRENGTH as ENTROPY_PASSWORD_VALIDATOR_STRENGTH;
    /// RandomGenerator::randomToken('sha1')
    pub fn random_token() -> String {
        super::random_generator::RandomGenerator::random_token_sha1()
    }
    /// Member::generateRandomPassword()
    pub fn generate_random_password() -> String {
        super::member::Member::generate_random_password()
    }
    /// EntropyPasswordValidator: PasswordStrengthValidator::estimateStrength()
    pub fn estimate_strength(password: &str) -> u8 {
        super::validation::entropy_password_validator::EntropyPasswordValidator::estimate_strength(password)
    }
    /// PasswordEncryptor_Blowfish::encrypt()
    pub fn blowfish(password: &str, salt: &str) -> Option<String> {
        PasswordEncryptorBlowfish::blowfish(password, salt)
    }
    /// PasswordEncryptor_Blowfish::salt()
    pub fn blowfish_salt() -> String {
        PasswordEncryptorBlowfish::salt_value()
    }
    /// Member::encryptWithUserSettings()
    pub fn encrypt_with_user_settings(algorithm: Option<&str>, salt: Option<&str>, string: &str) -> Option<String> {
        super::member::Member::encrypt_with_settings(algorithm, salt, string)
    }
}
pub mod member;
pub use member::Member;
/// Member::getCMSFields() and its record API by their former path
pub mod member_cms_fields {
    pub use super::member::{add_extension, Member as MemberRecord, MemberExtension, CLASS};
}
pub mod member_csv_bulk_loader;
pub mod member_password;
pub mod member_validator;
pub mod permission;
pub mod permission_group;
pub mod permission_failure_exception;
pub mod member_group_set;
pub mod permission_checkbox_set_field;
pub mod permission_checkbox_set_field_readonly;
/// RememberLoginHash and the cookie handler by their former paths
pub mod remember {
    pub use super::member_authenticator::cookie_authentication_handler::{device_cookie, token_cookie};
    pub use super::remember_login_hash::{add_extension, RememberLoginHash, RememberLoginHashExtension, device_expiry_days, token_expiry_days};
    /// `$rememberLoginHash->LoginSessionID = $id; $rememberLoginHash->write()`
    pub fn link_login_session(store: &crate::orm::DataStore, hash_id: i64, login_session_id: i64) {
        RememberLoginHash::link_login_session(store, hash_id, login_session_id)
    }
}
pub mod remember_login_hash;
pub mod request_authentication_handler;
pub mod security_token;
pub mod basic_auth;
pub mod basic_auth_middleware;
pub mod password_expiration_middleware;
pub mod null_security_token;
pub mod sudo_mode;
pub mod authentication_handler;
pub mod authenticator;
pub mod authentication_middleware;
pub use authentication_handler::AuthenticationHandler;
pub use authentication_middleware::{add_middleware, AuthenticatedMiddleware};
pub use request_authentication_handler::{add_authentication_handler, HandlerOrder};
/// the request's IdentityStore (RequestAuthenticationHandler)
pub type Auth = request_authentication_handler::RequestAuthenticationHandler;
pub use security_token::security_token;



use crate::orm::DataStore;
use crate::control::request::HttpRequest;


/// The DataObject classes of this package (DataObjectSchema registry)
pub fn register_classes(reg: &mut dyn FnMut(&'static crate::orm::data_object_schema::ClassSpec, &'static dyn crate::orm::data_object::DataObjectHooks)) {
    reg(&group::SPEC, &group::SINGLETON);
    reg(&permission::SPEC, &permission::Permission);
    reg(&member::SPEC, &member::SINGLETON);
    reg(&member_password::SPEC, &member_password::MemberPassword);
    reg(&permission_role::SPEC, &permission_role::SINGLETON);
    reg(&permission_role_code::SPEC, &permission_role_code::PermissionRoleCode);
    reg(&login_attempt::SPEC, &login_attempt::LoginAttempt);
    reg(&remember_login_hash::SPEC, &remember_login_hash::SINGLETON);
}

const MEMBER_CLASS: &str = "SilverStripe\\Security\\Member";
/// Public alias of the `SilverStripe\Security\Member` class name (for crates/modules outside `security`).
pub const _MEMBER_CLASS: &str = MEMBER_CLASS;

/// Lowercase hex SHA-1 of a string (PHP `sha1($s)`).
pub fn sha1_hex(s: &str) -> String {
    use sha1::{Digest, Sha1};
    Sha1::digest(s.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

