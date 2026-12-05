//! `SilverStripe\Assets\Filesystem` – helpers for folders on the local filesystem.

use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// config `file_create_mask`
pub const FILE_CREATE_MASK: u32 = 0o2775;
/// config `folder_create_mask`
pub const FOLDER_CREATE_MASK: u32 = 0o2775;

/// makeFolder(): creates the folder and its missing parents (with folder_create_mask, under the umask)
pub fn make_folder(folder: &Path) -> std::io::Result<()> {
    if let Some(base) = folder.parent().filter(|b| !b.as_os_str().is_empty()) {
        if !base.exists() {
            make_folder(base)?;
        }
    }
    if !folder.exists() {
        std::fs::DirBuilder::new().mode(FOLDER_CREATE_MASK).create(folder)?;
    }
    Ok(())
}

/// Symfony Filesystem::remove(): a file, link or folder with everything in it
fn remove(path: &Path) -> std::io::Result<()> {
    match std::fs::symlink_metadata(path) {
        Ok(m) if m.is_dir() => std::fs::remove_dir_all(path),
        Ok(_) => std::fs::remove_file(path),
        Err(_) => Ok(()),
    }
}

/// removeFolder(): the folder, or with `contents_only` only what is in it
pub fn remove_folder(folder: &Path, contents_only: bool) -> std::io::Result<()> {
    if !contents_only {
        return remove(folder);
    }
    for entry in std::fs::read_dir(folder)? {
        remove(&entry?.path())?;
    }
    Ok(())
}

/// remove_folder_if_empty(): removes the folder when it is empty and says whether it did.
/// As in PHP, the recursive check looks at `is_dir($entry)` relative to the working directory, so it never
/// matches a subfolder; a folder with any entry is kept.
pub fn remove_folder_if_empty(folder: &Path, recursive: bool) -> bool {
    let Ok(entries) = std::fs::read_dir(folder) else { return false };
    for entry in entries.flatten() {
        let name = PathBuf::from(entry.file_name());
        if recursive && name.is_dir() && remove_folder_if_empty(&name, true) {
            continue;
        }
        return false;
    }
    std::fs::remove_dir(folder).is_ok()
}

/// scandir() order
fn scandir(folder: &Path) -> Vec<String> {
    let mut items: Vec<String> = std::fs::read_dir(folder)
        .map(|rd| rd.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect())
        .unwrap_or_default();
    items.sort();
    items
}

/// folderModTime(): the latest modification time (unix seconds) of the files below the folder (relative
/// to `base_folder` unless absolute), only of the extensions given; hidden entries are skipped
pub fn folder_mod_time(base_folder: &Path, folder: &str, extension_list: Option<&[&str]>) -> i64 {
    let folder = if is_absolute(folder) { PathBuf::from(folder) } else { base_folder.join(folder) };
    let mut mod_time = 0;
    for item in scandir(&folder) {
        if item.starts_with('.') {
            continue;
        }
        let path = folder.join(&item);
        if path.is_dir() {
            mod_time = mod_time.max(folder_mod_time(base_folder, &path.to_string_lossy(), extension_list));
        } else {
            let accept = match extension_list.filter(|l| !l.is_empty()) {
                Some(list) => {
                    let ext = item.rfind('.').map(|i| &item[i + 1..]).unwrap_or(&item).to_lowercase();
                    list.contains(&ext.as_str())
                }
                None => true,
            };
            if accept {
                let mtime = std::fs::metadata(&path)
                    .and_then(|m| m.modified())
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map(|d| d.as_secs() as i64)
                    .unwrap_or(0);
                mod_time = mod_time.max(mtime);
            }
        }
    }
    mod_time
}

/// isAbsolute() (not Windows)
pub fn is_absolute(filename: &str) -> bool {
    filename.starts_with('/')
}

/// file_create_mask applied to a file this code created
pub fn apply_file_create_mask(path: &Path) -> std::io::Result<()> {
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(FILE_CREATE_MASK))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders() {
        let root = std::env::temp_dir().join(format!("ss-fs-test-{}", std::process::id()));
        let deep = root.join("a/b/c");
        make_folder(&deep).unwrap();
        assert!(deep.is_dir());
        std::fs::write(deep.join("x.TXT"), "1").unwrap();
        assert!(folder_mod_time(&root, "a", Some(&["txt"])) > 0);
        assert_eq!(folder_mod_time(&root, "a", Some(&["php"])), 0);
        assert!(!remove_folder_if_empty(&root.join("a"), true));
        remove_folder(&root.join("a/b"), true).unwrap();
        assert!(root.join("a/b").is_dir() && !root.join("a/b/c").exists());
        assert!(remove_folder_if_empty(&root.join("a/b"), true));
        remove_folder(&root, false).unwrap();
        assert!(!root.exists());
        assert!(is_absolute("/x") && !is_absolute("x"));
    }
}
