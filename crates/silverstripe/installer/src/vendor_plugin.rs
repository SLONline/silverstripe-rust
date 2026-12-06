//! `SilverStripe\VendorPlugin\VendorExposeTask` – exposing module resources.
//!
//! silverstripe/vendor-plugin: VendorExposeTask with the `auto` method (symlinks where the OS
//! allows them, else copies) – each package's `extra.expose` folders under
//! `public/_resources/<install path>/`.

use std::path::Path;

use serde_json::Value;

use crate::Package;

/// RESOURCES_DIR inside the public folder
pub const RESOURCES_DIR: &str = "_resources";

/// VendorPlugin's .htaccess of the resources folder (resources/.htaccess of the plugin)
const HTACCESS: &str = "# Block .method file\n<Files .method>\n    Require all denied\n</Files>\n\n# Prevent file listings\n<IfModule mod_dir.c>\n    DirectoryIndex disabled\n    DirectorySlash On\n</IfModule>\n";

/// Exposes the `extra.expose` folders of every package under `public/_resources/` and writes the resources `.htaccess`.
pub fn expose_all(base: &Path, packages: &[Package]) -> Result<(), String> {
    let public = if base.join("public").is_dir() { base.join("public") } else { base.to_path_buf() };
    let resources = public.join(RESOURCES_DIR);
    std::fs::create_dir_all(&resources).map_err(|e| e.to_string())?;
    // the plugin's own .htaccess when it is installed, else the one it ships
    let htaccess = std::fs::read_to_string(base.join("vendor/silverstripe/vendor-plugin/resources/.htaccess")).unwrap_or_else(|_| HTACCESS.to_string());
    std::fs::write(resources.join(".htaccess"), htaccess).map_err(|e| e.to_string())?;
    std::fs::write(resources.join(".method"), "auto").map_err(|e| e.to_string())?;
    for p in packages {
        let Some(expose) = p.extra().and_then(|e| e.get("expose")).and_then(Value::as_array) else { continue };
        let pkg_dir = base.join(&p.install_path);
        for path in expose.iter().filter_map(Value::as_str) {
            let path = path.trim_matches('/');
            let src = pkg_dir.join(path);
            if !src.exists() {
                return Err(format!("Could not find exposed path \"{path}\" of {}", p.name()));
            }
            let dest = resources.join(&p.install_path).join(path);
            if dest.symlink_metadata().is_ok() {
                continue;
            }
            let parent = dest.parent().unwrap();
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            let target = crate::relative_path(parent, &src);
            #[cfg(unix)]
            std::os::unix::fs::symlink(&target, &dest).map_err(|e| format!("{}: {e}", dest.display()))?;
            #[cfg(not(unix))]
            copy_dir(&src, &dest)?;
        }
    }
    Ok(())
}

#[cfg(not(unix))]
fn copy_dir(src: &Path, dest: &Path) -> Result<(), String> {
    if src.is_file() {
        std::fs::copy(src, dest).map_err(|e| e.to_string())?;
        return Ok(());
    }
    std::fs::create_dir_all(dest).map_err(|e| e.to_string())?;
    for e in std::fs::read_dir(src).map_err(|e| e.to_string())?.flatten() {
        copy_dir(&e.path(), &dest.join(e.file_name()))?;
    }
    Ok(())
}
