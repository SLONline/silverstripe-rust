//! SilverStripe\Core\Manifest\ManifestFileFinder (with SilverStripe\Assets\FileFinder::find()):
//! a breadth first walk of the project that only enters modules (`_config.php`, `_config/` or a
//! composer type `silverstripe-vendormodule` / `silverstripe-theme`), sorted like `scandir()`.

use std::path::{Path, PathBuf};

const CONFIG_FILE: &str = "_config.php";
const CONFIG_DIR: &str = "_config";
const COMPOSER_FILE: &str = "composer.json";
const COMPOSER_DIR: &str = "composer";
const COMPOSER_TYPES: &[&str] = &["silverstripe-vendormodule", "silverstripe-theme"];
const EXCLUDE_FILE: &str = "_manifest_exclude";
const LANG_DIR: &str = "lang";
const TESTS_DIR: &str = "tests";
const VENDOR_DIR: &str = "vendor";
const THEMES_DIR: &str = "themes";
/// ASSETS_DIR, RESOURCES_DIR
const ROOT_IGNORED: &[&str] = &["assets", "_resources"];
/// FileFinder::$vcs_dirs
const VCS_DIRS: &[&str] = &[".git", ".svn", ".hg", ".bzr", "node_modules"];

/// `ManifestFileFinder`: finds the PHP files of the project's modules.
pub struct ManifestFileFinder {
    /// `ignore_tests` option: skip `tests` directories.
    pub ignore_tests: bool,
    /// `include_themes` option: also walk the `themes` directory.
    pub include_themes: bool,
}

fn basename(p: &Path) -> String {
    p.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
}

fn up_levels(p: &Path, depth: i32) -> Option<PathBuf> {
    if depth < 0 {
        return None;
    }
    let mut p = p.to_path_buf();
    for _ in 0..depth {
        p = p.parent().map(|x| x.to_path_buf()).unwrap_or(p);
    }
    Some(p)
}

/// scandir(): entries sorted by bytes, without . and ..
pub fn scandir(path: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(path)
        .map(|rd| rd.filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().into_owned()).collect())
        .unwrap_or_default();
    v.sort_by(|a, b| a.as_bytes().cmp(b.as_bytes()));
    v
}

impl ManifestFileFinder {
    /// FileFinder::find(): `file_callback(basename, pathname, depth)` for every accepted file
    pub fn find(&self, base: &Path, file_callback: &mut dyn FnMut(&str, &Path, i32)) {
        self.find_with_dirs(base, file_callback, &mut |_, _, _| {});
    }

    /// FileFinder::find() with a `dir_callback(basename, pathname, depth)` for every accepted directory
    pub fn find_with_dirs(&self, base: &Path, file_callback: &mut dyn FnMut(&str, &Path, i32), dir_callback: &mut dyn FnMut(&str, &Path, i32)) {
        let mut paths: std::collections::VecDeque<(PathBuf, i32)> = std::collections::VecDeque::new();
        paths.push_back((base.to_path_buf(), 0));
        while let Some((path, depth)) = paths.pop_front() {
            for name in scandir(&path) {
                let p = path.join(&name);
                if p.is_dir() {
                    if !self.accept_dir(&name, &p, depth + 1) {
                        continue;
                    }
                    dir_callback(&name, &p, depth + 1);
                    paths.push_back((p, depth + 1));
                } else {
                    // min_depth 1
                    if depth < 1 {
                        continue;
                    }
                    file_callback(&name, &p, depth);
                }
            }
        }
    }

    /// FileFinder::find() with a `dir_callback(basename, pathname, depth)` for every accepted directory and
    /// the extra `ignore_dirs` names (files are not reported)
    pub fn find_dirs(&self, base: &Path, ignore_dirs: &[&str], dir_callback: &mut dyn FnMut(&str, &Path, i32)) {
        let mut paths: std::collections::VecDeque<(PathBuf, i32)> = std::collections::VecDeque::new();
        paths.push_back((base.to_path_buf(), 0));
        while let Some((path, depth)) = paths.pop_front() {
            for name in scandir(&path) {
                let p = path.join(&name);
                if p.is_dir() {
                    if ignore_dirs.contains(&name.as_str()) || !self.accept_dir(&name, &p, depth + 1) {
                        continue;
                    }
                    dir_callback(&name, &p, depth + 1);
                    paths.push_back((p, depth + 1));
                }
            }
        }
    }

    /// ManifestFileFinder::acceptDir()
    fn accept_dir(&self, basename: &str, pathname: &Path, depth: i32) -> bool {
        if self.is_inside_ignored(basename, pathname, depth) {
            return false;
        }
        if self.is_inside_vendor(pathname, depth) {
            // Skip nested vendor folders (e.g. vendor/silverstripe/framework/vendor)
            if depth == 4 && basename == VENDOR_DIR {
                return false;
            }
            // Keep searching if we could have a subdir module
            if depth < 3 {
                return true;
            }
            // Stop searching if we are in a non-module library
            let library = up_levels(pathname, depth - 3).unwrap();
            if !self.is_directory_module(&basename_of(&library), &library, 3) {
                return false;
            }
        }
        if self.include_themes && self.is_inside_themes(pathname, depth) {
            return true;
        }
        if !self.is_inside_module(basename, pathname, depth) {
            return false;
        }
        // FileFinder::acceptDir(): ignore_vcs, ignore_dirs [node_modules]
        !VCS_DIRS.contains(&basename) && basename != "node_modules"
    }

    fn is_inside_vendor(&self, pathname: &Path, depth: i32) -> bool {
        up_levels(pathname, depth - 1).map(|p| basename(&p) == VENDOR_DIR).unwrap_or(false)
    }

    fn is_inside_themes(&self, pathname: &Path, depth: i32) -> bool {
        up_levels(pathname, depth - 1).map(|p| basename(&p) == THEMES_DIR).unwrap_or(false)
    }

    fn any_parents(&self, basename: &str, pathname: &Path, depth: i32, cb: &dyn Fn(&str, &Path, i32) -> bool) -> bool {
        let mut basename = basename.to_string();
        let mut pathname = pathname.to_path_buf();
        let mut depth = depth;
        while depth >= 0 {
            if cb(&basename, &pathname, depth) {
                return true;
            }
            pathname = pathname.parent().map(|p| p.to_path_buf()).unwrap_or(pathname);
            basename = basename_of(&pathname);
            depth -= 1;
        }
        false
    }

    fn is_inside_ignored(&self, basename: &str, pathname: &Path, depth: i32) -> bool {
        self.any_parents(basename, pathname, depth, &|b, p, d| self.is_directory_ignored(b, p, d))
    }

    fn is_inside_module(&self, basename: &str, pathname: &Path, depth: i32) -> bool {
        self.any_parents(basename, pathname, depth, &|b, p, d| self.is_directory_module(b, p, d))
    }

    /// ManifestFileFinder::isDirectoryModule()
    pub fn is_directory_module(&self, _basename: &str, pathname: &Path, depth: i32) -> bool {
        let in_vendor = self.is_inside_vendor(pathname, depth);
        if depth > 0 && depth != if in_vendor { 3 } else { 1 } {
            return false;
        }
        if pathname.join(CONFIG_FILE).exists() || pathname.join(CONFIG_DIR).exists() {
            return true;
        }
        if let Ok(s) = std::fs::read_to_string(pathname.join(COMPOSER_FILE)) {
            if let Ok(j) = serde_json::from_str::<serde_json::Value>(&s) {
                let t = j.get("type").and_then(|t| t.as_str()).unwrap_or("");
                return COMPOSER_TYPES.contains(&t);
            }
        }
        false
    }

    /// ManifestFileFinder::isDirectoryIgnored()
    fn is_directory_ignored(&self, basename: &str, pathname: &Path, depth: i32) -> bool {
        if depth == 0 {
            return false;
        }
        if pathname.join(EXCLUDE_FILE).exists() {
            return true;
        }
        if depth == 2 && basename == COMPOSER_DIR && self.is_inside_vendor(pathname, depth) {
            return true;
        }
        if basename == LANG_DIR || basename == "node_modules" || (self.ignore_tests && basename == TESTS_DIR) {
            return true;
        }
        depth == 1 && ROOT_IGNORED.contains(&basename)
    }
}

fn basename_of(p: &Path) -> String {
    basename(p)
}
