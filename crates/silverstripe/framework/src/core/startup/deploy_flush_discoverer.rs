//! SilverStripe\Core\Startup\DeployFlushDiscoverer – flush once after a deployment
//! (SS_FLUSH_ON_DEPLOY: the resource whose time is newer than the manifest cache)

use super::flush_discoverer::FlushDiscoverer;
use crate::core::environment::Environment;
use crate::php_serialize::PhpValue;

/// `DeployFlushDiscoverer`: flushes once after a deployment (SS_FLUSH_ON_DEPLOY).
#[derive(Default)]
pub struct DeployFlushDiscoverer {
    /// the class manifest's cache timestamp (None: the Rust server keeps no manifest cache)
    cache_timestamp: Option<i64>,
}

fn file_time(path: &str) -> i64 {
    use std::os::unix::fs::MetadataExt;
    match std::fs::metadata(path) {
        Ok(m) => m.mtime().max(m.ctime()),
        Err(_) => 0,
    }
}

impl DeployFlushDiscoverer {
    /// __construct(Kernel $kernel)
    pub fn new(cache_timestamp: Option<i64>) -> DeployFlushDiscoverer {
        DeployFlushDiscoverer { cache_timestamp }
    }

    /// getCacheTimestamp()
    fn get_cache_timestamp(&self) -> i64 {
        self.cache_timestamp.unwrap_or(0)
    }

    /// getDeployResource()
    fn get_deploy_resource(&self) -> Option<String> {
        let resource = Environment::get_env("SS_FLUSH_ON_DEPLOY");
        match resource {
            None | Some(PhpValue::Bool(false)) => None,
            Some(PhpValue::Bool(true)) => Some(file!().to_string()),
            Some(v) => Some(format!("{}/{}", crate::default_base_path().display(), v.to_php_string())),
        }
    }

    /// getDeployTimestamp($resource)
    fn get_deploy_timestamp(&self, resource: &str) -> i64 {
        file_time(resource)
    }
}

impl FlushDiscoverer for DeployFlushDiscoverer {
    fn should_flush(&self) -> Option<bool> {
        let resource = self.get_deploy_resource()?;
        let deploy = self.get_deploy_timestamp(&resource);
        let cache = self.get_cache_timestamp();
        if deploy != 0 && cache != 0 && deploy > cache {
            return Some(true);
        }
        None
    }
}
