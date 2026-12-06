//! SilverStripe\Control\SimpleResourceURLGenerator – the URL of a file or a module resource: the
//! public folder, else `_resources/`, with a nonce (`?m=`) of the file

use std::collections::HashMap;
use std::sync::RwLock;

use super::director::Director;
use crate::core::config::config::Config;
use crate::core::path::Path;
use crate::manifest::module_resource::ModuleResource;

/// PHP class name of `SimpleResourceURLGenerator` (config lookups).
pub const CLASS: &str = "SilverStripe\\Control\\SimpleResourceURLGenerator";

/// RESOURCES_DIR
const RESOURCES_DIR: &str = "_resources";

/// ManifestFileFinder::VENDOR_DIR
const VENDOR_DIR: &str = "vendor";

/// `string|ModuleResource $relativePath` of urlForResource()
#[derive(Clone, Debug)]
pub enum Resource {
    /// A path relative to the project root.
    Path(String),
    /// A module resource.
    Module(ModuleResource),
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}

#[derive(Default)]
/// `SilverStripe\Control\SimpleResourceURLGenerator`: the URL of a file or module resource.
pub struct SimpleResourceURLGenerator {
    nonce_style: Option<String>,
    /// Director::baseFolder() of this generator (the Engine's project root)
    base_folder: Option<String>,
    /// the nonce of a file (opcache.validate_timestamps=0 equivalent: once per file and process)
    nonces: RwLock<HashMap<String, Option<String>>>,
}

impl SimpleResourceURLGenerator {
    /// the Injector service: `properties: NonceStyle: mtime` (_config/resources.yml), files under
    /// `base_folder`
    pub fn new(base_folder: std::path::PathBuf) -> Self {
        let mut g = SimpleResourceURLGenerator { base_folder: Some(base_folder.to_string_lossy().into_owned()), ..Default::default() };
        let _ = g.set_nonce_style(Some("mtime"));
        g
    }

    /// getNonceStyle()
    pub fn get_nonce_style(&self) -> Option<&str> {
        self.nonce_style.as_deref()
    }

    /// setNonceStyle($nonceStyle): mtime, sha1, md5 or None to disable
    pub fn set_nonce_style(&mut self, nonce_style: Option<&str>) -> Result<&mut Self, String> {
        if let Some(s) = nonce_style.filter(|s| !s.is_empty() && *s != "0") {
            if !["mtime", "sha1", "md5"].contains(&s) {
                return Err(format!("NonceStyle '{s}' is not supported"));
            }
        }
        self.nonce_style = nonce_style.map(str::to_string);
        self.nonces.write().unwrap().clear();
        Ok(self)
    }

    fn base_folder(&self) -> String {
        self.base_folder.clone().unwrap_or_else(Director::base_folder)
    }

    /// Director::publicFolder() of the base folder
    fn public_folder(&self) -> String {
        let folder = self.base_folder();
        let public_dir = Director::public_dir();
        if public_dir.is_empty() {
            return folder;
        }
        Path::join(&[&folder, &public_dir]).unwrap_or(folder)
    }

    /// urlForResource($relativePath): the domain-relative URL (Director::baseURL() prefixed) with a
    /// nonce for files
    pub fn url_for_resource(&self, relative_path: &Resource) -> String {
        let mut query = String::new();
        let (exists, absolute_path, relative_path) = match relative_path {
            Resource::Module(r) => self.resolve_module_resource(r),
            // Path is not relative, and probably not of this site
            Resource::Path(p) if Director::is_absolute_url(p) => return p.clone(),
            Resource::Path(p) => {
                let mut p = p.clone();
                // Save querystring for later
                if p.contains('?') {
                    let mut parts = p.split('?');
                    let path = parts.next().unwrap_or("").to_string();
                    query = parts.next().unwrap_or("").to_string();
                    p = path;
                }
                self.resolve_public_resource(&p)
            }
        };
        if !exists {
            // trigger_error("File {$relativePath} does not exist", E_USER_NOTICE)
        }
        // Switch slashes for URL
        let mut relative_url = crate::core::convert::slashes(&relative_path, "/", true);
        // Apply url rewrites
        for (from, to) in Config::for_class(CLASS).get_string_map("url_rewrites") {
            relative_url = crate::php_regex::preg_replace(&from, &to, &relative_url);
        }
        // Apply nonce
        // Don't add nonce to directories
        if let (Some(style), true, Some(abs)) = (self.nonce_style.as_deref().filter(|s| !s.is_empty()), exists, absolute_path.as_deref()) {
            if std::path::Path::new(abs).is_file() {
                if !query.is_empty() {
                    query.push('&');
                }
                query.push_str(&format!("m={}", self.nonce(style, abs).unwrap_or_default()));
            }
        }
        // Add back querystring
        if !query.is_empty() {
            relative_url.push('?');
            relative_url.push_str(&query);
        }
        format!("{}{relative_url}", Director::base_url())
    }

    /// filemtime() / sha1_file() / md5_file() of a file
    fn nonce(&self, style: &str, path: &str) -> Option<String> {
        let key = format!("{style}:{path}");
        if let Some(n) = self.nonces.read().unwrap().get(&key) {
            return n.clone();
        }
        let n = match style {
            "mtime" => std::fs::metadata(path)
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs().to_string()),
            "sha1" => std::fs::read(path).ok().map(|b| hex(&<sha1::Sha1 as sha1::Digest>::digest(&b))),
            _ => std::fs::read(path).ok().map(|b| hex(&<md5::Md5 as md5::Digest>::digest(&b))),
        };
        self.nonces.write().unwrap().insert(key, n.clone());
        n
    }

    /// resolveModuleResource($resource): [$exists, $absolutePath, $relativePath]
    fn resolve_module_resource(&self, resource: &ModuleResource) -> (bool, Option<String>, String) {
        // Load from module resource
        let mut relative_path = resource.get_relative_path();
        let exists = resource.exists();
        let absolute_path = resource.get_path();
        // Rewrite to _resources with public directory
        if !Director::public_dir().is_empty() {
            // All resources mapped directly to _resources/
            relative_path = Path::join(&[RESOURCES_DIR, &relative_path]).unwrap_or(relative_path);
        } else if relative_path.to_lowercase().starts_with(&format!("{VENDOR_DIR}/")) {
            // If there is no public folder, map to _resources/ but trim leading vendor/ too (4.0 compat)
            relative_path = Path::join(&[RESOURCES_DIR, &relative_path[VENDOR_DIR.len()..]]).unwrap_or(relative_path);
        }
        (exists, Some(absolute_path), relative_path)
    }

    /// inferPublicResourceRequired(&$relativePath): a `public/` prefix (removed) asks for a public file
    fn infer_public_resource_required(relative_path: &mut String) -> bool {
        // Normalise path
        *relative_path = Path::normalise(relative_path, true);
        // Detect public-only request
        let public_only = relative_path.to_lowercase().starts_with("public/");
        if public_only {
            *relative_path = relative_path.get(Director::public_dir().len() + 1..).unwrap_or("").to_string();
        }
        public_only
    }

    /// resolvePublicResource($relativePath): the public folder first, else the base folder exposed in
    /// `_resources/`
    fn resolve_public_resource(&self, relative_path: &str) -> (bool, Option<String>, String) {
        let mut relative_path = relative_path.to_string();
        // Determine if we should search both public and base resources, or only public
        let public_only = Self::infer_public_resource_required(&mut relative_path);
        // Search public folder first, and unless `public/` is prefixed, also private base path
        let public_path = Path::join(&[&self.public_folder(), &relative_path]).unwrap_or_default();
        if std::path::Path::new(&public_path).exists() {
            // String is a literal url committed directly to public folder
            return (true, Some(public_path), relative_path);
        }
        // Fall back to private path (and assume expose will make this available to _resources/)
        let private_path = Path::join(&[&self.base_folder(), &relative_path]).unwrap_or_default();
        if !public_only && std::path::Path::new(&private_path).exists() {
            // String is private but exposed to _resources/, so rewrite to the symlinked base
            let relative_path = Path::join(&[RESOURCES_DIR, &relative_path]).unwrap_or(relative_path);
            return (true, Some(private_path), relative_path);
        }
        // File doesn't exist, fail
        (false, None, relative_path)
    }

    /// ModuleResourceLoader::resourceURL() – `vendor/module: path` notation or plain paths; a module
    /// that is not installed throws in PHP (here the plain path's URL)
    pub fn module_resource_url(&self, res: &str) -> String {
        match crate::manifest::module_resource_loader::ModuleResourceLoader::resource_url(res, self) {
            Ok(Some(url)) => url,
            Ok(None) => String::new(),
            Err(_) => self.url_for_resource(&Resource::Path(res.to_string())),
        }
    }
}

impl crate::manifest::resource_url_generator::ResourceURLGenerator for SimpleResourceURLGenerator {
    fn url_for_resource(&self, resource: &Resource) -> String {
        SimpleResourceURLGenerator::url_for_resource(self, resource)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::module_resource_loader::ModuleResourceLoader as L;

    fn mtime(rel: &str) -> String {
        let p = crate::default_base_path().join(rel);
        std::fs::metadata(p).unwrap().modified().unwrap().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs().to_string()
    }

    #[test]
    fn resolves_resources_like_php() {
        // PHP 8.5: ModuleResourceLoader::resourceURL() / resourcePath()
        let g = SimpleResourceURLGenerator::new(crate::default_base_path());
        let admin = "vendor/silverstripe/admin/client/dist/styles/GridField_print.css";
        let cases = [
            ("silverstripe/admin:client/dist/styles/GridField_print.css", format!("/_resources/{admin}?m={}", mtime(admin)), admin.to_string()),
            (" silverstripe/admin : client/dist ", "/silverstripe/admin : client/dist".into(), " silverstripe/admin : client/dist ".into()),
            (
                "silverstripe/framework:client/styles/nope.css",
                "/_resources/vendor/silverstripe/framework/client/styles/nope.css".into(),
                "vendor/silverstripe/framework/client/styles/nope.css".into(),
            ),
            ("public/favicon.ico", format!("/favicon.ico?m={}", mtime("public/favicon.ico")), "public/favicon.ico".into()),
            ("favicon.ico", format!("/favicon.ico?m={}", mtime("public/favicon.ico")), "favicon.ico".into()),
            ("public/nope", "/nope".into(), "public/nope".into()),
            ("app/_config", "/_resources/app/_config".into(), "app/_config".into()),
            ("http://x.com/a.js", "http://x.com/a.js".into(), "http://x.com/a.js".into()),
            ("//cdn/x", "//cdn/x".into(), "//cdn/x".into()),
            ("themes/nope/css/layout.css?v=1", "/themes/nope/css/layout.css?v=1".into(), "themes/nope/css/layout.css?v=1".into()),
            ("composer.json", format!("/_resources/composer.json?m={}", mtime("composer.json")), "composer.json".into()),
        ];
        for (r, url, path) in cases {
            assert_eq!(L::resource_url(r, &g).unwrap().unwrap(), url, "{r}");
            assert_eq!(L::resource_path(r).unwrap().unwrap(), path, "{r}");
        }
        assert_eq!(
            L::resource_url("nope/nope:x", &g).unwrap_err(),
            "Can't find module 'nope/nope', the composer.json file may be missing from the modules installation directory"
        );
        assert_eq!(L::resource_url("", &g), Ok(None));
        let mut g = g;
        assert!(g.set_nonce_style(Some("crc")).is_err());
        g.set_nonce_style(None).unwrap();
        assert_eq!(g.url_for_resource(&Resource::Path("composer.json".into())), "/_resources/composer.json");
    }
}
