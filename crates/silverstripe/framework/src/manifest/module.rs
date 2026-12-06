//! `SilverStripe\Core\Manifest\Module` – a module directory: its composer.json, name and paths.

use std::path::Path;

/// `Module`: a module directory with its composer data.
#[derive(Clone, Debug)]
pub struct Module {
    path: String,
    base_path: String,
    composer_data: Option<serde_json::Value>,
}

impl Module {
    /// __construct($path, $basePath)
    pub fn new(path: &str, base_path: &str) -> Module {
        let path = normalise(path);
        let base_path = normalise(base_path);
        let composer_data = Self::load_composer(&path);
        Module { path, base_path, composer_data }
    }

    /// loadComposer()
    fn load_composer(path: &str) -> Option<serde_json::Value> {
        let s = std::fs::read_to_string(Path::new(path).join("composer.json")).ok()?;
        serde_json::from_str(&s).ok()
    }

    /// getName()
    pub fn get_name(&self) -> String {
        self.get_composer_name().unwrap_or_else(|| self.get_short_name())
    }

    /// getComposerName()
    pub fn get_composer_name(&self) -> Option<String> {
        self.composer_data.as_ref()?.get("name")?.as_str().map(str::to_string)
    }

    /// getExposedFolders()
    pub fn get_exposed_folders(&self) -> Vec<String> {
        self.extra("expose").and_then(|v| v.as_array().cloned()).unwrap_or_default().iter().filter_map(|v| v.as_str().map(str::to_string)).collect()
    }

    fn extra(&self, key: &str) -> Option<&serde_json::Value> {
        self.composer_data.as_ref()?.get("extra")?.get(key)
    }

    /// getShortName()
    pub fn get_short_name(&self) -> String {
        if self.path == self.base_path && self.composer_data.is_some() {
            if let Some(n) = self.extra("installer-name").and_then(|v| v.as_str()) {
                return n.to_string();
            }
            if let Some(name) = self.get_composer_name() {
                return name.split('/').nth(1).unwrap_or("").to_string();
            }
        }
        basename(&self.path)
    }

    /// getResourcesDir()
    pub fn get_resources_dir(&self) -> String {
        self.extra("resources-dir").and_then(|v| v.as_str()).unwrap_or("").to_string()
    }

    /// getPath()
    pub fn get_path(&self) -> &str {
        &self.path
    }

    /// getResource($path): a file or folder of this module
    pub fn get_resource(&self, path: &str) -> Result<super::module_resource::ModuleResource, String> {
        let path = crate::core::path::Path::normalise(path, true);
        if path.is_empty() {
            return Err("$path is required".into());
        }
        super::module_resource::ModuleResource::new(self.clone(), &path)
    }

    /// getRelativePath()
    pub fn get_relative_path(&self) -> String {
        if self.path == self.base_path {
            return String::new();
        }
        self.path.get(self.base_path.len() + 1..).unwrap_or("").to_string()
    }
}

fn basename(p: &str) -> String {
    p.rsplit('/').next().unwrap_or(p).to_string()
}

/// Path::normalise($path): forward slashes, no trailing slash
pub fn normalise(path: &str) -> String {
    let p = path.replace('\\', "/");
    let trimmed = p.trim_end_matches('/');
    if trimmed.is_empty() && p.starts_with('/') { "/".into() } else { trimmed.to_string() }
}
