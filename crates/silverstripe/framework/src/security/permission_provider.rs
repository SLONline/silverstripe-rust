//! `SilverStripe\Security\PermissionProvider` (interface) – a class that declares permission codes.
//! The codes are listed through the providers registered with
//! [`crate::security::permission::register_provider`] (PHP finds the implementors through
//! ClassInfo::implementorsOf()); `T::provide_permissions` is such a provider.

use crate::security::permission::PermissionDef;
use crate::view::Engine;

/// `PermissionProvider`: a class that provides permission codes.
pub trait PermissionProvider {
    /// providePermissions(): code => ['name', 'category', 'help', 'sort'] (translated through the
    /// engine's i18n)
    fn provide_permissions(e: &Engine) -> Vec<PermissionDef>;
}
