//! `SilverStripe\Core\Manifest\ModuleResource` – a file or folder of a module

use super::module::Module;
use crate::control::simple_resource_url_generator::{Resource, SimpleResourceURLGenerator};
use crate::core::path::Path;

/// `ModuleResource`: a file or folder of a module.
#[derive(Clone, Debug)]
pub struct ModuleResource {
    /// Owner module
    module: Module,
    /// Path to this resource relative to containing dir
    relative_path: String,
}

impl ModuleResource {
    /// __construct(Module $module, $relativePath)
    pub fn new(module: Module, relative_path: &str) -> Result<ModuleResource, String> {
        let relative_path = Path::normalise(relative_path, true);
        if relative_path.is_empty() {
            return Err("Resource cannot have empty path".into());
        }
        Ok(ModuleResource { module, relative_path })
    }

    /// getPath(): the absolute path to this resource
    pub fn get_path(&self) -> String {
        Path::join(&[self.module.get_path(), &self.relative_path]).unwrap_or_default()
    }

    /// getRelativePath(): the path relative to BASE_PATH
    pub fn get_relative_path(&self) -> String {
        // Root module
        let parent = self.module.get_relative_path();
        if parent.is_empty() {
            return self.relative_path.clone();
        }
        Path::join(&[&parent, &self.relative_path]).unwrap_or_default()
    }

    /// getURL(): the Injector's ResourceURLGenerator for this resource
    pub fn get_url(&self, generator: &SimpleResourceURLGenerator) -> String {
        generator.url_for_resource(&Resource::Module(self.clone()))
    }

    /// Link()
    pub fn link(&self, generator: &SimpleResourceURLGenerator) -> String {
        self.get_url(generator)
    }

    /// exists()
    pub fn exists(&self) -> bool {
        std::path::Path::new(&self.get_path()).exists()
    }

    /// getModule()
    pub fn get_module(&self) -> &Module {
        &self.module
    }

    /// getRelativeResource($path): a resource relative to this one
    pub fn get_relative_resource(&self, path: &str) -> Result<ModuleResource, String> {
        // Defer to parent module
        let relative_to_module = Path::join(&[&self.relative_path, path])?;
        self.get_module().get_resource(&relative_to_module)
    }
}

impl std::fmt::Display for ModuleResource {
    /// __toString()
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.get_relative_path())
    }
}
