//! `SilverStripe\Core\TempFolder` – the folder for the project's temporary files

use std::os::unix::fs::PermissionsExt;

use super::environment::Environment;
use super::path::Path;
use crate::php_serialize::PhpValue;

/// PHP_VERSION: the PHP version whose behaviour this port follows (part of the temp folder name)
pub const PHP_VERSION: &str = "8.5.3";

/// `SilverStripe\Core\TempFolder`: locates and creates the project's temp folder.
pub struct TempFolder;

impl TempFolder {
    /// getTempFolder($base): `<parent>/<user>-<php version>`, created when missing
    pub fn get_temp_folder(base: &str) -> Result<String, String> {
        let parent = Self::get_temp_parent_folder(base)?;
        let version: String = PHP_VERSION.chars().map(|c| if c.is_alphanumeric() || "_-.+".contains(c) { c } else { '-' }).collect();
        let folder_name = format!("{}-{version}", Self::get_temp_folder_username());
        let subfolder = Path::join(&[&parent, &folder_name])?;
        if !std::path::Path::new(&subfolder).exists() {
            let _ = std::fs::create_dir(&subfolder);
        }
        Ok(subfolder)
    }

    /// getTempFolderUsername(): the process user (posix), else APACHE_RUN_USER, USER, USERNAME
    pub fn get_temp_folder_username() -> String {
        let env = |n: &str| match Environment::get_env(n) {
            Some(PhpValue::Str(s)) if !s.is_empty() => Some(s),
            _ => None,
        };
        let user = posix_user().or_else(|| env("APACHE_RUN_USER")).or_else(|| env("USER")).or_else(|| env("USERNAME")).unwrap_or_else(|| "unknown".into());
        user.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-').collect()
    }

    /// getTempParentFolder($base): `<base>/silverstripe-cache` when it exists, else one in the
    /// system temp folder (falling back to the local one)
    fn get_temp_parent_folder(base: &str) -> Result<String, String> {
        let local_path = Path::join(&[base, "silverstripe-cache"])?;
        if std::path::Path::new(&local_path).exists() {
            ensure_mode(&local_path);
            return Ok(local_path);
        }
        let name = format!("silverstripe-cache{}", base.replace([' ', '/', ':', '\\'], "-"));
        let mut temp_path = Path::join(&[&sys_get_temp_dir(), &name])?;
        if !std::path::Path::new(&temp_path).exists() {
            make_dir_0777(&temp_path);
        } else {
            ensure_mode(&temp_path);
        }
        let mut worked = is_writable_dir(&temp_path);
        if !worked {
            temp_path = local_path;
            if !std::path::Path::new(&temp_path).exists() {
                make_dir_0777(&temp_path);
            }
            worked = is_writable_dir(&temp_path);
        }
        if !worked {
            return Err("Permission problem gaining access to a temp folder. Please create a folder named silverstripe-cache in the base folder of the installation and ensure it has the correct permissions".into());
        }
        Ok(temp_path)
    }
}

/// sys_get_temp_dir(): TMPDIR without its trailing slash, else /tmp
fn sys_get_temp_dir() -> String {
    match std::env::var("TMPDIR") {
        Ok(t) if !t.is_empty() => {
            let t = t.trim_end_matches('/');
            if t.is_empty() { "/".into() } else { t.to_string() }
        }
        _ => "/tmp".into(),
    }
}

/// posix_getpwuid(posix_getuid())['name']
fn posix_user() -> Option<String> {
    // SAFETY: getpwuid returns a pointer into static storage or null; the name is copied at once
    unsafe {
        let pw = libc::getpwuid(libc::getuid());
        if pw.is_null() || (*pw).pw_name.is_null() {
            return None;
        }
        let name = std::ffi::CStr::from_ptr((*pw).pw_name).to_string_lossy().into_owned();
        (!name.is_empty()).then_some(name)
    }
}

fn ensure_mode(path: &str) {
    if let Ok(m) = std::fs::metadata(path) {
        if m.permissions().mode() & 0o777 != 0o777 {
            let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o777));
        }
    }
}

fn make_dir_0777(path: &str) {
    if std::fs::create_dir(path).is_ok() {
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o777));
    }
}

fn is_writable_dir(path: &str) -> bool {
    let Ok(c) = std::ffi::CString::new(path) else { return false };
    // SAFETY: access() only reads the NUL-terminated path
    std::path::Path::new(path).exists() && unsafe { libc::access(c.as_ptr(), libc::W_OK) == 0 }
}
