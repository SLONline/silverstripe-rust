//! `SilverStripe\Core\CoreKernel` – boots the environment, manifests and config of a project.
//! PHP's runtime settings (error_reporting, memory limit, mb_*), the error handler and the
//! database globals have no counterpart here: the Rust application connects to the database itself.

use std::path::Path;

use super::base_kernel::BaseKernel;
use super::environment_loader::EnvironmentLoader;
use super::kernel::Kernel;

/// `SilverStripe\Core\CoreKernel`: the kernel that boots a project's environment, manifests and config.
pub struct CoreKernel {
    /// The base kernel state (base path, environment, manifests).
    pub base: BaseKernel,
    boot_database: bool,
    flush: Option<bool>,
}

impl CoreKernel {
    /// __construct($basePath): the project's `.env` is loaded first (includes/constants.php)
    pub fn new(base_path: &str) -> CoreKernel {
        let _ = EnvironmentLoader::load_file(&Path::new(base_path).join(".env"), false);
        CoreKernel { base: BaseKernel::new(base_path), boot_database: true, flush: None }
    }

    /// setBootDatabase($bool)
    pub fn set_boot_database(&mut self, b: bool) -> &mut Self {
        self.boot_database = b;
        self
    }
}

impl Kernel for CoreKernel {
    /// boot($flush)
    fn boot(&mut self, flush: bool) -> Result<(), String> {
        self.flush = Some(flush);
        self.base.boot_manifests(flush);
        self.base.boot_configs();
        self.base.set_booted(true);
        Ok(())
    }

    fn is_flushed(&self) -> Option<bool> {
        self.flush
    }

    fn get_environment(&self) -> String {
        self.base.get_environment()
    }

    fn set_environment(&mut self, environment: &str) -> Result<(), String> {
        self.base.set_environment(environment)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The modules sorted the way PHP's kernel sorts them ($SS_KERNEL_MODULES: a JSON list of names)
    #[test]
    #[ignore]
    fn boot_sorts_modules() {
        let Ok(expected) = std::env::var("SS_KERNEL_MODULES") else { return };
        let base = crate::default_base_path().to_string_lossy().into_owned();
        let mut k = CoreKernel::new(&base);
        k.boot(false).unwrap();
        let names: Vec<String> = crate::manifest::module_loader::ModuleLoader::inst().get_manifest().unwrap().get_modules().map(|m| m.get_name()).collect();
        let expected: Vec<String> = serde_json::from_str(&expected).unwrap();
        assert_eq!(names, expected);
    }
}
