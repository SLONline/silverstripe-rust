//! `SilverStripe\Assets\Flysystem\ProtectedAssetAdapter` – the protected store's adapter. Ported: the
//! server configuration file AssetAdapter::configureServer() writes when the adapter is created
//! (`.htaccess` from ProtectedAssetAdapter_HTAccess.ss: deny all direct access).

use std::path::Path;

use crate::store::{write_atomic, Visibility};

/// `SilverStripe\Assets\Flysystem\ProtectedAssetAdapter`
pub struct ProtectedAssetAdapter;

impl ProtectedAssetAdapter {
    /// AssetAdapter::configureServer() with default_server 'apache' (the protected adapter writes
    /// its files with the public visibility too)
    pub fn configure_server(root: &Path, force_overwrite: bool) {
        let file = root.join(".htaccess");
        if force_overwrite || !file.exists() {
            let _ = std::fs::create_dir_all(root);
            let _ = write_atomic(&file, HT_ACCESS.as_bytes(), Visibility::Public);
        }
    }
}

/// templates/SilverStripe/Assets/Flysystem/ProtectedAssetAdapter_HTAccess.ss
const HT_ACCESS: &str = "Require all denied\nRewriteRule .* - [F]\n";
