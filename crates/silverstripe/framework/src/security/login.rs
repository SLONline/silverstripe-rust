//! The Security controller and its MemberAuthenticator handlers by their former path
pub use super::security::{action_themes, add_extension, SecurityExtension, ALLOWED_ACTIONS};
/// the Security controller
pub type SecurityCtx<'a> = super::security::Security<'a>;
