//! `SilverStripe\Assets\FileFinder` – a breadth first search for files below a folder, with filters on
//! names, depth and callbacks.
//! Rust difference: `name_regex` / `dir_regex` are Rust regular expressions (no PHP delimiters).

use regex::Regex;

/// $vcs_dirs
pub const VCS_DIRS: &[&str] = &[".git", ".svn", ".hg", ".bzr", "node_modules"];

/// callback($basename, $pathname, $depth)
pub type Callback = Box<dyn Fn(&str, &str, i64) -> bool>;
/// file_callback / dir_callback($basename, $pathname, $depth)
pub type Visitor = Box<dyn Fn(&str, &str, i64)>;

/// $default_options
#[derive(Default)]
pub struct FileFinder {
    /// `name_regex`: only files whose name matches.
    pub name_regex: Option<Regex>,
    /// `dir_regex`: only directories whose name matches.
    pub dir_regex: Option<Regex>,
    /// `accept_callback`: whether to accept a file or directory.
    pub accept_callback: Option<Callback>,
    /// `accept_dir_callback`: whether to accept a directory.
    pub accept_dir_callback: Option<Callback>,
    /// `accept_file_callback`: whether to accept a file.
    pub accept_file_callback: Option<Callback>,
    /// `file_callback`: called for every accepted file.
    pub file_callback: Option<Visitor>,
    /// `dir_callback`: called for every accepted directory.
    pub dir_callback: Option<Visitor>,
    /// `ignore_files`: file names to skip.
    pub ignore_files: Option<Vec<String>>,
    /// `ignore_dirs`: directory names to skip.
    pub ignore_dirs: Option<Vec<String>>,
    /// `ignore_vcs`: skip the `VCS_DIRS` directories.
    pub ignore_vcs: bool,
    /// `min_depth`: the depth below which files are not returned.
    pub min_depth: Option<i64>,
    /// `max_depth`: the deepest level to search.
    pub max_depth: Option<i64>,
}

impl FileFinder {
    /// A finder with the default options (`ignore_vcs` on).
    pub fn new() -> Self {
        FileFinder { ignore_vcs: true, ..Default::default() }
    }

    /// scandir(): sorted names
    fn scandir(path: &str) -> Vec<String> {
        let mut items: Vec<String> = std::fs::read_dir(path)
            .map(|rd| rd.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect())
            .unwrap_or_default();
        items.sort();
        items
    }

    /// find(): the paths of all the files the filters accept
    pub fn find(&self, base: &str) -> Vec<String> {
        let mut base = base.trim_end_matches('/').to_string();
        // Special case for a base path of /, eg. a chroot environment
        if base.is_empty() {
            base = "/".into();
        }
        let mut paths = std::collections::VecDeque::from([(base, 0i64)]);
        let mut found = vec![];
        while let Some((path, depth)) = paths.pop_front() {
            let prefix = if path == "/" { String::new() } else { path.clone() };
            for basename in Self::scandir(&path) {
                let pathname = format!("{prefix}/{basename}");
                if std::path::Path::new(&pathname).is_dir() {
                    if !self.accept_dir(&basename, &pathname, depth + 1) {
                        continue;
                    }
                    if let Some(cb) = &self.dir_callback {
                        cb(&basename, &pathname, depth + 1);
                    }
                    paths.push_back((pathname, depth + 1));
                } else {
                    if !self.accept_file(&basename, &pathname, depth) {
                        continue;
                    }
                    if let Some(cb) = &self.file_callback {
                        cb(&basename, &pathname, depth);
                    }
                    found.push(pathname);
                }
            }
        }
        found
    }

    /// acceptDir()
    pub fn accept_dir(&self, basename: &str, pathname: &str, depth: i64) -> bool {
        if self.dir_regex.as_ref().is_some_and(|r| !r.is_match(basename)) {
            return false;
        }
        if self.ignore_vcs && VCS_DIRS.contains(&basename) {
            return false;
        }
        if self.ignore_dirs.as_ref().is_some_and(|i| i.iter().any(|d| d == basename)) {
            return false;
        }
        if self.max_depth.is_some_and(|m| m != 0 && depth > m) {
            return false;
        }
        if self.accept_callback.as_ref().is_some_and(|cb| !cb(basename, pathname, depth)) {
            return false;
        }
        !self.accept_dir_callback.as_ref().is_some_and(|cb| !cb(basename, pathname, depth))
    }

    /// acceptFile()
    pub fn accept_file(&self, basename: &str, pathname: &str, depth: i64) -> bool {
        if self.name_regex.as_ref().is_some_and(|r| !r.is_match(basename)) {
            return false;
        }
        if self.ignore_files.as_ref().is_some_and(|i| i.iter().any(|f| f == basename)) {
            return false;
        }
        if self.min_depth.is_some_and(|m| m != 0 && depth < m) {
            return false;
        }
        if self.accept_callback.as_ref().is_some_and(|cb| !cb(basename, pathname, depth)) {
            return false;
        }
        !self.accept_file_callback.as_ref().is_some_and(|cb| !cb(basename, pathname, depth))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn find() {
        let root = std::env::temp_dir().join(format!("ss-ff-test-{}", std::process::id()));
        for d in ["a/b", ".git", "node_modules"] {
            std::fs::create_dir_all(root.join(d)).unwrap();
        }
        for f in ["top.php", "a/one.php", "a/b/two.txt", ".git/x.php", "node_modules/y.php"] {
            std::fs::write(root.join(f), "").unwrap();
        }
        let base = root.to_string_lossy().to_string();
        let rel = |v: Vec<String>| v.into_iter().map(|p| p[base.len()..].to_string()).collect::<Vec<_>>();
        let f = FileFinder::new();
        assert_eq!(rel(f.find(&base)), ["/top.php", "/a/one.php", "/a/b/two.txt"]);
        let f = FileFinder { name_regex: Some(Regex::new(r"\.php$").unwrap()), min_depth: Some(1), ..FileFinder::new() };
        assert_eq!(rel(f.find(&format!("{base}/"))), ["/a/one.php"]);
        let f = FileFinder { max_depth: Some(1), ..FileFinder::new() };
        assert_eq!(rel(f.find(&base)), ["/top.php", "/a/one.php"]);
        std::fs::remove_dir_all(&root).unwrap();
    }
}
