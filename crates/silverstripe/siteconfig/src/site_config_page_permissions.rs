//! `SilverStripe\SiteConfig\SiteConfigPagePermissions` (siteconfig/code/SiteConfigPagePermissions.php): the root
//! permission provider for pages in the SiteTree root (`PermissionChecker.sitetree` DefaultPermissions in
//! cms/_config/permissions.yml).

use framework::orm::DataStore;
use framework::security::inherited_permissions::DefaultPermissionChecker;
use framework::security::Member;

use crate::site_config::SiteConfigStore;

/// SiteConfigPagePermissions over the request's data store (SiteConfig::current_site_config())
pub struct SiteConfigPagePermissions<'a> {
    /// The request's data store.
    pub store: &'a DataStore,
}

impl<'a> SiteConfigPagePermissions<'a> {
    /// The permission checker over `store`.
    pub fn new(store: &'a DataStore) -> Self {
        SiteConfigPagePermissions { store }
    }

    /// canCreate(): can root objects be created? (SiteConfig::canCreateTopLevel() without the member argument:
    /// the current user)
    pub fn can_create(&self, _member: Option<&Member>) -> bool {
        self.store.site_config().can_create_top_level(self.store, self.store.viewer.as_deref())
    }
}

impl DefaultPermissionChecker for SiteConfigPagePermissions<'_> {
    /// canView(): can root be viewed?
    fn can_view(&self, member: Option<&Member>) -> bool {
        self.store.site_config().can_view_pages(self.store, member.or(self.store.viewer.as_deref()))
    }
    /// canEdit(): can root be edited?
    fn can_edit(&self, member: Option<&Member>) -> bool {
        self.store.site_config().can_edit_pages(self.store, member.or(self.store.viewer.as_deref()))
    }
    /// canDelete(): same as canEdit
    fn can_delete(&self, member: Option<&Member>) -> bool {
        self.can_edit(member)
    }
    /// canCreate(): SiteConfig::canCreateTopLevel() of the current member ($member is not passed on)
    fn can_create(&self, member: Option<&Member>) -> bool {
        SiteConfigPagePermissions::can_create(self, member)
    }
}
