//! `SilverStripe\Core\Manifest\ModuleResourceLoader` – `vendor/module:path` resources, the
//! `$resourcePath()` and `$resourceURL()` template globals

use std::sync::OnceLock;

use regex::Regex;

use super::module_loader::ModuleLoader;
use super::module_manifest::ModuleManifest;
use crate::control::simple_resource_url_generator::{Resource, SimpleResourceURLGenerator};

/// `ModuleResourceLoader`: resolves `vendor/module:path` resource strings.
#[derive(Default)]
pub struct ModuleResourceLoader;

impl ModuleResourceLoader {
    /// resolvePath($resource): the path relative to the base dir of a `vendor/module:path` resource;
    /// any other string as it is (None for a blank one)
    pub fn resolve_path(&self, resource: &str) -> Result<Option<String>, String> {
        // Skip blank resources
        if resource.is_empty() || resource == "0" {
            return Ok(None);
        }
        Ok(Some(match self.resolve_resource(resource)? {
            Resource::Module(r) => r.get_relative_path(),
            Resource::Path(p) => p,
        }))
    }

    /// resolveURL($resource): the URL of a resource by the ResourceURLGenerator
    pub fn resolve_url(&self, resource: &str, generator: &SimpleResourceURLGenerator) -> Result<Option<String>, String> {
        // Skip blank resources
        if resource.is_empty() || resource == "0" {
            return Ok(None);
        }
        // Resolve resource to reference
        let resource = self.resolve_resource(resource)?;
        // Resolve resource to url
        Ok(Some(generator.url_for_resource(&resource)))
    }

    /// resourcePath($resource)
    pub fn resource_path(resource: &str) -> Result<Option<String>, String> {
        Self.resolve_path(resource)
    }

    /// resourceURL($resource)
    pub fn resource_url(resource: &str, generator: &SimpleResourceURLGenerator) -> Result<Option<String>, String> {
        Self.resolve_url(resource, generator)
    }

    /// get_template_global_variables()
    pub fn get_template_global_variables() -> &'static [&'static str] {
        &["resourcePath", "resourceURL"]
    }

    /// resolveResource($resource): a ModuleResource for `vendor/module:path`, else the string
    pub fn resolve_resource(&self, resource: &str) -> Result<Resource, String> {
        static RE: OnceLock<Regex> = OnceLock::new();
        // String of the form vendor/package:resource. Excludes "http://bla" as that's an absolute URL
        let re = RE.get_or_init(|| Regex::new(r"^ *(?<module>[^/: ]+/[^/: ]+) *: *(?<resource>[^ ]*)$").unwrap());
        let Some(m) = re.captures(resource) else {
            return Ok(Resource::Path(resource.to_string()));
        };
        let module = &m["module"];
        let resource = &m["resource"];
        // the server has no booted kernel: the manifest of the base path (CoreKernel::__construct())
        if !ModuleLoader::inst().has_manifest() {
            ModuleLoader::inst().push_manifest(ModuleManifest::new(&crate::default_base_path().to_string_lossy()));
        }
        let module_obj = ModuleLoader::get_module(module).ok_or_else(|| {
            format!("Can't find module '{module}', the composer.json file may be missing from the modules installation directory")
        })?;
        Ok(Resource::Module(module_obj.get_resource(resource)?))
    }
}
