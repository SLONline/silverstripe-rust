//! silverstripe/session-manager: login sessions per device (LoginSession), their revocation and garbage collection

pub mod controllers;
pub mod extensions;
pub mod form_fields;
pub mod jobs;
pub mod middleware;
pub mod models;
pub mod security;
pub mod services;
pub mod tasks;

pub use models::login_session::LoginSession;

/// The DataObject classes of the module
pub fn register_orm() {
    framework::orm::data_object_schema::register_class(&models::login_session::SPEC, &models::login_session::HOOKS);
    framework::orm::data_object_schema::register_extension(extensions::member_extension::CLASS, &extensions::member_extension::ORM_INSTANCE);
    // LoginSession config the GridField of the relation reads
    framework::forms::form_scaffolder_relations::register_model_config(
        models::login_session::CLASS,
        framework::forms::form_scaffolder_relations::ModelConfig {
            summary_fields: &[("IPAddress", "IP Address"), ("LastAccessed", "Last Accessed"), ("Created", "Signed In"), ("FriendlyUserAgent", "User Agent")],
            searchable_fields: Some(&["IPAddress"]),
            require_sudo_mode: false,
            plural_name: None,
        },
    );
}

/// _config/config.yml: Member and RememberLoginHash extensions, the LoginSessionLogIn (after the core handlers) and
/// LoginSessionLogOut (before) authentication handlers, LoginSessionMiddleware
pub fn register() {
    use framework::security::{add_authentication_handler, add_middleware, HandlerOrder};
    framework::security::member_cms_fields::add_extension(&extensions::member_extension::INSTANCE);
    framework::security::remember::add_extension(&extensions::remember_login_hash_extension::INSTANCE);
    add_authentication_handler(HandlerOrder::AfterCore, &security::log_in_authentication_handler::INSTANCE);
    add_authentication_handler(HandlerOrder::BeforeCore, &security::log_out_authentication_handler::INSTANCE);
    add_middleware(&middleware::login_session_middleware::INSTANCE);
}
