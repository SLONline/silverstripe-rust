//! `Composer\Downloader\ZipDownloader` – the parts used by `ss-rust new`.
//!
//! Composer's FileDownloader / ZipDownloader: dist archives in a local cache, extracted into the
//! package's install path without the archive's top folder.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::Package;

/// The download cache (`~/.cache/ss-rust/files/<vendor>/<name>/<reference>.zip`, like composer's
/// `cache-files-dir`)
pub struct Cache {
    /// The cache folder.
    pub dir: PathBuf,
    agent: ureq::Agent,
}

impl Cache {
    /// A cache in `dir` with an HTTP agent for the downloads.
    pub fn new(dir: PathBuf) -> Self {
        let agent = ureq::AgentBuilder::new()
            .user_agent(concat!("ss-rust-installer/", env!("CARGO_PKG_VERSION")))
            .timeout_connect(std::time::Duration::from_secs(30))
            .timeout_read(std::time::Duration::from_secs(300))
            .build();
        Cache { dir, agent }
    }

    /// $SS_RUST_CACHE_DIR, else $XDG_CACHE_HOME/ss-rust, else ~/.cache/ss-rust
    pub fn default_dir() -> Self {
        let dir = std::env::var_os("SS_RUST_CACHE_DIR")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("XDG_CACHE_HOME").map(|d| PathBuf::from(d).join("ss-rust")))
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache/ss-rust")))
            .unwrap_or_else(|| std::env::temp_dir().join("ss-rust-cache"));
        Cache::new(dir)
    }

    /// The archive of `name` at `reference`: from the cache, else downloaded from `url`
    pub fn fetch(&self, name: &str, reference: &str, url: &str) -> Result<PathBuf, String> {
        let safe_ref: String = reference.chars().map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_' { c } else { '-' }).collect();
        let path = self.dir.join("files").join(name).join(format!("{safe_ref}.zip"));
        if path.is_file() && zip_ok(&path) {
            return Ok(path);
        }
        std::fs::create_dir_all(path.parent().unwrap()).map_err(|e| format!("{}: {e}", self.dir.display()))?;
        let url = github_codeload_url(url);
        let mut last = String::new();
        for attempt in 0..4 {
            if attempt > 0 {
                std::thread::sleep(std::time::Duration::from_secs(1 << attempt));
            }
            let mut req = self.agent.get(&url);
            if url.starts_with("https://api.github.com/") {
                if let Ok(token) = std::env::var("GITHUB_TOKEN") {
                    req = req.set("Authorization", &format!("Bearer {token}"));
                }
            }
            match req.call() {
                Ok(res) => {
                    let mut data = Vec::new();
                    if let Err(e) = res.into_reader().read_to_end(&mut data) {
                        last = format!("{url}: {e}");
                        continue;
                    }
                    let tmp = path.with_extension(format!("zip.{}.part", std::process::id()));
                    std::fs::File::create(&tmp).and_then(|mut f| f.write_all(&data)).map_err(|e| format!("{}: {e}", tmp.display()))?;
                    if !zip_ok(&tmp) {
                        let _ = std::fs::remove_file(&tmp);
                        last = format!("{url}: not a zip archive");
                        continue;
                    }
                    std::fs::rename(&tmp, &path).map_err(|e| e.to_string())?;
                    return Ok(path);
                }
                Err(ureq::Error::Status(code, _)) if code == 404 => return Err(format!("The \"{url}\" file could not be downloaded (HTTP 404)")),
                Err(e) => last = format!("The \"{url}\" file could not be downloaded: {e}"),
            }
        }
        Err(last)
    }
}

fn zip_ok(path: &Path) -> bool {
    std::fs::File::open(path).ok().and_then(|f| zip::ZipArchive::new(f).ok()).is_some()
}

/// api.github.com/repos/o/r/zipball/ref → codeload.github.com/o/r/legacy.zip/ref: the same archive
/// (export-ignore applied, one top folder) without the API's 60 requests/hour limit
pub fn github_codeload_url(url: &str) -> String {
    if let Some(rest) = url.strip_prefix("https://api.github.com/repos/") {
        let parts: Vec<&str> = rest.splitn(4, '/').collect();
        if parts.len() == 4 && parts[2] == "zipball" {
            return format!("https://codeload.github.com/{}/{}/legacy.zip/{}", parts[0], parts[1], parts[3]);
        }
    }
    url.to_string()
}

/// ZipDownloader::extract() + moving the single top folder's contents into `dest`
pub fn extract(zip_path: &Path, dest: &Path) -> Result<(), String> {
    let f = std::fs::File::open(zip_path).map_err(|e| format!("{}: {e}", zip_path.display()))?;
    let mut zip = zip::ZipArchive::new(f).map_err(|e| format!("{}: {e}", zip_path.display()))?;
    // the archive's single top folder (GitHub: owner-repo-sha/)
    let mut tops = std::collections::BTreeSet::new();
    for i in 0..zip.len() {
        let e = zip.by_index(i).map_err(|e| e.to_string())?;
        if let Some(n) = e.enclosed_name() {
            if let Some(first) = n.components().next() {
                tops.insert(first.as_os_str().to_owned());
            }
        }
    }
    let strip = tops.len() == 1 && {
        // a single top-level file is not a folder to strip
        (0..zip.len()).any(|i| zip.by_index(i).ok().and_then(|e| e.enclosed_name()).is_some_and(|n| n.components().count() > 1))
    };
    std::fs::create_dir_all(dest).map_err(|e| format!("{}: {e}", dest.display()))?;
    for i in 0..zip.len() {
        let mut e = zip.by_index(i).map_err(|e| e.to_string())?;
        let Some(name) = e.enclosed_name() else { continue };
        let rel: PathBuf = if strip { name.components().skip(1).collect() } else { name };
        if rel.as_os_str().is_empty() {
            continue;
        }
        let out = dest.join(&rel);
        let mode = e.unix_mode();
        if e.is_dir() {
            std::fs::create_dir_all(&out).map_err(|e| format!("{}: {e}", out.display()))?;
            continue;
        }
        if let Some(p) = out.parent() {
            std::fs::create_dir_all(p).map_err(|e| format!("{}: {e}", p.display()))?;
        }
        if mode.is_some_and(|m| m & 0o170000 == 0o120000) {
            let mut target = String::new();
            e.read_to_string(&mut target).map_err(|e| e.to_string())?;
            let _ = std::fs::remove_file(&out);
            #[cfg(unix)]
            std::os::unix::fs::symlink(&target, &out).map_err(|e| format!("{}: {e}", out.display()))?;
            continue;
        }
        let mut data = Vec::with_capacity(e.size() as usize);
        e.read_to_end(&mut data).map_err(|e| e.to_string())?;
        std::fs::write(&out, &data).map_err(|e| format!("{}: {e}", out.display()))?;
        #[cfg(unix)]
        if let Some(m) = mode {
            use std::os::unix::fs::PermissionsExt;
            if m & 0o111 != 0 {
                let _ = std::fs::set_permissions(&out, std::fs::Permissions::from_mode(0o755));
            }
        }
    }
    Ok(())
}

/// The dist url and reference of a lock package
pub fn dist_of(p: &Package) -> Result<(String, String), String> {
    let dist = p.json.get("dist").and_then(Value::as_object).ok_or_else(|| format!("{}: no dist in composer.lock", p.name()))?;
    let kind = dist.get("type").and_then(Value::as_str).unwrap_or_default();
    if kind != "zip" {
        return Err(format!("{}: dist type \"{kind}\" is not supported (only zip)", p.name()));
    }
    let url = dist.get("url").and_then(Value::as_str).unwrap_or_default().to_string();
    let reference = dist
        .get("reference")
        .and_then(Value::as_str)
        .map(str::to_string)
        .or_else(|| p.json.get("version").and_then(Value::as_str).map(str::to_string))
        .unwrap_or_default();
    Ok((url, reference))
}

/// Download (8 at a time) and extract every package into its install path
pub fn install_all(cache: &Cache, packages: &[Package], base: &Path, progress: impl Fn(&Package) + Sync) -> Result<(), String> {
    let next = std::sync::atomic::AtomicUsize::new(0);
    let errors = std::sync::Mutex::new(Vec::<String>::new());
    let archives = std::sync::Mutex::new(vec![None::<PathBuf>; packages.len()]);
    std::thread::scope(|s| {
        for _ in 0..8 {
            s.spawn(|| loop {
                let i = next.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                let Some(p) = packages.get(i) else { break };
                match dist_of(p).and_then(|(url, r)| cache.fetch(p.name(), &r, &url)) {
                    Ok(path) => archives.lock().unwrap()[i] = Some(path),
                    Err(e) => errors.lock().unwrap().push(e),
                }
            });
        }
    });
    let errors = errors.into_inner().unwrap();
    if !errors.is_empty() {
        return Err(errors.join("\n"));
    }
    // extract in lock order, as composer reports it
    for (p, zip) in packages.iter().zip(archives.into_inner().unwrap()) {
        progress(p);
        let zip = zip.expect("downloaded");
        let dest = base.join(&p.install_path);
        if dest.exists() {
            std::fs::remove_dir_all(&dest).map_err(|e| format!("{}: {e}", dest.display()))?;
        }
        extract(&zip, &dest)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn codeload() {
        assert_eq!(
            super::github_codeload_url("https://api.github.com/repos/silverstripe/silverstripe-framework/zipball/abc123"),
            "https://codeload.github.com/silverstripe/silverstripe-framework/legacy.zip/abc123"
        );
        assert_eq!(super::github_codeload_url("https://example.com/x.zip"), "https://example.com/x.zip");
    }
}
