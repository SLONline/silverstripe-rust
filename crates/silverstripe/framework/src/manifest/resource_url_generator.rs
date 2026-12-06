//! `SilverStripe\Core\Manifest\ResourceURLGenerator` (interface) – the URL of a file or module
//! resource (the Injector service is SimpleResourceURLGenerator)

use crate::control::simple_resource_url_generator::Resource;

/// `ResourceURLGenerator`: generates the URL of a resource.
pub trait ResourceURLGenerator {
    /// urlForResource($resource): the URL of a resource (a path relative to the base path, or a
    /// ModuleResource)
    fn url_for_resource(&self, resource: &Resource) -> String;
}
