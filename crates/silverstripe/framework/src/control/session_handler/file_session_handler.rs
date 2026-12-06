//! SilverStripe\Control\SessionHandler\FileSessionHandler – sessions in files (`sess_<id>`), with the
//! expiry checked on read

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use super::abstract_session_handler::AbstractSessionHandler;
use super::{log_error, now_timestamp, SessionHandlerInterface};

/// PHP class name of `FileSessionHandler`.
pub const CLASS: &str = "SilverStripe\\Control\\SessionHandler\\FileSessionHandler";

/// `SilverStripe\Control\SessionHandler\FileSessionHandler`: sessions stored in files.
pub struct FileSessionHandler {
    base_dir: PathBuf,
    num_sub_dirs: usize,
    mode: u32,
}

impl Default for FileSessionHandler {
    fn default() -> Self {
        FileSessionHandler { base_dir: PathBuf::new(), num_sub_dirs: 0, mode: 0o600 }
    }
}

/// `umask()`
fn umask() -> u32 {
    // SAFETY: umask() only swaps the process mask; it is set back at once
    unsafe {
        let m = libc::umask(0o022);
        libc::umask(m);
        m as u32
    }
}

/// tempnam($dir, $prefix): a new empty file (mode 0600) named prefix + 6 random characters
fn tempnam(dir: &Path, prefix: &str) -> std::io::Result<PathBuf> {
    const CHARS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
    for _ in 0..100 {
        let rnd = crate::control::session::random_hex(6);
        let suffix: String = rnd.as_bytes().chunks(2).map(|c| CHARS[u8::from_str_radix(std::str::from_utf8(c).unwrap(), 16).unwrap() as usize % CHARS.len()] as char).collect();
        let path = dir.join(format!("{prefix}{suffix}"));
        match std::fs::OpenOptions::new().write(true).create_new(true).mode_0600().open(&path) {
            Ok(_) => return Ok(path),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(std::io::Error::other("tempnam failed"))
}

trait Mode0600 {
    fn mode_0600(&mut self) -> &mut Self;
}

impl Mode0600 for std::fs::OpenOptions {
    fn mode_0600(&mut self) -> &mut Self {
        use std::os::unix::fs::OpenOptionsExt;
        self.mode(0o600)
    }
}

/// Symfony Filesystem::dumpFile(): a temp file next to the target, renamed over it
fn dump_file(path: &Path, content: &[u8]) -> std::io::Result<()> {
    let dir = path.parent().unwrap_or(Path::new("."));
    if !dir.is_dir() {
        std::fs::create_dir_all(dir)?;
    }
    let base = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let tmp = tempnam(dir, &base)?;
    let result = (|| {
        std::fs::write(&tmp, content)?;
        let mode = match std::fs::metadata(path) {
            Ok(m) => m.permissions().mode() & 0o7777,
            Err(_) => 0o666 & !umask(),
        };
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(mode))?;
        std::fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

/// Finder ->in($dir)->files()->name('sess_*')->ignoreDotFiles(true)
fn session_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        let path = e.path();
        match e.file_type() {
            Ok(t) if t.is_dir() => session_files(&path, out),
            Ok(_) if name.starts_with(FileSessionHandler::SESSION_FILE_PREFIX) && path.is_file() => out.push(path),
            _ => {}
        }
    }
}

fn mtime(path: &Path) -> Option<i64> {
    let m = std::fs::metadata(path).ok()?.modified().ok()?;
    Some(m.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs() as i64)
}

impl FileSessionHandler {
    /// `FileSessionHandler::SESSION_FILE_PREFIX`: the prefix of session file names.
    pub const SESSION_FILE_PREFIX: &'static str = "sess_";

    /// setSavePath($path): `N;MODE;/path`
    fn set_save_path(&mut self, path: &str) -> Result<(), String> {
        // If session.save-path is empty, we should use the tmp dir.
        let mut path = if path.is_empty() { std::env::temp_dir().to_string_lossy().trim_end_matches('/').to_string() } else { path.to_string() };
        if path.contains(';') {
            let mut parts: Vec<&str> = path.split(';').collect();
            let num_parts = parts.len();
            if num_parts > 3 {
                return Err("$path was invalid".into());
            }
            self.num_sub_dirs = crate::php_serialize::PhpValue::str(parts.remove(0)).to_int().max(0) as usize;
            if num_parts == 3 {
                self.mode = Self::ensure_value_is_octal(parts.remove(0));
            }
            path = parts.remove(0).to_string();
        }
        self.base_dir = PathBuf::from(path);
        Ok(())
    }

    /// getFilePath($id)
    fn get_file_path(&self, id: &str) -> PathBuf {
        let mut p = self.base_dir.clone();
        for c in id.chars().take(self.num_sub_dirs) {
            p.push(c.to_string());
        }
        p.push(format!("{}{id}", Self::SESSION_FILE_PREFIX));
        p
    }

    /// ensureValueIsOctal($value)
    fn ensure_value_is_octal(value: &str) -> u32 {
        let value = if value.len() < 4 { format!("0{value}") } else { value.to_string() };
        // octdec() ignores the characters that aren't octal digits
        value.chars().filter(|c| ('0'..='7').contains(c)).fold(0u32, |a, c| a.wrapping_mul(8) + c.to_digit(8).unwrap())
    }

    /// needsPermissionUpdate($path)
    fn needs_permission_update(&self, path: &Path) -> bool {
        match std::fs::metadata(path) {
            Ok(m) => (m.permissions().mode() & 0o7777) != self.mode,
            Err(_) => true,
        }
    }

    /// getSafeExceptionMessage($exception, $id)
    fn get_safe_exception_message(message: &str, id: Option<&str>) -> String {
        if let Some(id) = id.filter(|i| !i.is_empty()) {
            return message.replace(id, "<session_id>");
        }
        crate::php_regex::preg_replace(&format!("/({})[,\\w\\-]+/", Self::SESSION_FILE_PREFIX), "$1<session_id>", message)
    }

    /// isSessionExpired($path)
    fn is_session_expired(&self, path: &Path) -> Result<bool, String> {
        let m_time = mtime(path).ok_or_else(|| "Could not read modified time of session file".to_string())?;
        Ok(m_time < now_timestamp() - AbstractSessionHandler::get_lifetime())
    }
}

impl SessionHandlerInterface for FileSessionHandler {
    fn close(&mut self) -> bool {
        // No action is required to close the session.
        true
    }

    fn destroy(&mut self, id: &str) -> bool {
        let path = self.get_file_path(id);
        // If we haven't even saved the file yet, there's no action required.
        if !path.exists() {
            return true;
        }
        match std::fs::remove_file(&path) {
            Ok(()) => true,
            Err(e) => {
                log_error(&format!("Could not remove session file: {}", Self::get_safe_exception_message(&e.to_string(), Some(id))));
                false
            }
        }
    }

    fn gc(&mut self, _max_lifetime: i64) -> Option<i64> {
        let max_lifetime = AbstractSessionHandler::get_lifetime();
        // Recursively find all session files in the base dir older than the max lifetime.
        let mut files = vec![];
        session_files(&self.base_dir, &mut files);
        let limit = now_timestamp() - max_lifetime;
        let mut num_removed = 0;
        let mut success = true;
        for file in files.into_iter().filter(|f| mtime(f).is_some_and(|t| t <= limit)) {
            match std::fs::remove_file(&file) {
                Ok(()) => num_removed += 1,
                Err(e) => {
                    log_error(&format!("Could not collect session file: {}", Self::get_safe_exception_message(&e.to_string(), None)));
                    success = false;
                }
            }
        }
        success.then_some(num_removed)
    }

    fn open(&mut self, path: &str, _name: &str) -> bool {
        if self.set_save_path(path).is_err() {
            log_error("Could not open session due to invalid save path");
            return false;
        }
        true
    }

    fn read(&mut self, id: &str) -> Result<Option<Vec<u8>>, String> {
        AbstractSessionHandler::check_session_id(id)?;
        let path = self.get_file_path(id);
        // If the file doesn't exist, it's a new session so just return empty string.
        if !path.exists() {
            return Ok(Some(vec![]));
        }
        match self.is_session_expired(&path) {
            Ok(true) => return Ok(Some(vec![])),
            Ok(false) => {}
            Err(e) => {
                log_error(&Self::get_safe_exception_message(&e, Some(id)));
                return Ok(None);
            }
        }
        match std::fs::read(&path) {
            Ok(b) => Ok(Some(b)),
            Err(e) => {
                log_error(&format!("Could not read session file: {}", Self::get_safe_exception_message(&e.to_string(), Some(id))));
                Ok(None)
            }
        }
    }

    fn write(&mut self, id: &str, data: &[u8]) -> bool {
        let path = self.get_file_path(id);
        // Create the file if it doesn't exist
        if !path.exists() {
            if let Err(e) = dump_file(&path, b"") {
                log_error(&format!("Could not create session file: {}", Self::get_safe_exception_message(&e.to_string(), Some(id))));
                return false;
            }
        }
        if self.needs_permission_update(&path) {
            if let Err(e) = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(self.mode)) {
                log_error(&format!("Could not set permissions for session file: {}", Self::get_safe_exception_message(&e.to_string(), Some(id))));
                return false;
            }
        }
        if let Err(e) = dump_file(&path, data) {
            log_error(&format!("Could not write to session file: {}", Self::get_safe_exception_message(&e.to_string(), Some(id))));
            return false;
        }
        true
    }

    fn validate_id(&mut self, id: &str) -> bool {
        let path = self.get_file_path(id);
        let file_exists = path.exists();
        match self.is_session_expired(&path) {
            Ok(expired) => file_exists && !expired,
            Err(e) => {
                if file_exists {
                    log_error(&Self::get_safe_exception_message(&e, Some(id)));
                }
                file_exists
            }
        }
    }

    fn update_timestamp(&mut self, id: &str, _data: &[u8]) -> bool {
        let path = self.get_file_path(id);
        // Symfony Filesystem::touch(): creates the file when it is missing
        let time = std::time::UNIX_EPOCH + std::time::Duration::from_secs(now_timestamp().max(0) as u64);
        let r = std::fs::OpenOptions::new().create(true).append(true).open(&path).and_then(|f| f.set_times(std::fs::FileTimes::new().set_modified(time).set_accessed(time)));
        match r {
            Ok(()) => true,
            Err(e) => {
                log_error(&format!("Could not update timestamp for session file: {}", Self::get_safe_exception_message(&e.to_string(), Some(id))));
                false
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp() -> PathBuf {
        let d = std::env::temp_dir().join(format!("ss-fsh-{}", crate::control::session::random_hex(6)));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn reads_writes_and_expires() {
        let dir = tmp();
        let mut h = FileSessionHandler::default();
        assert!(h.open(&format!("2;700;{}", dir.display()), "PHPSESSID"));
        assert_eq!(h.mode, 0o700);
        let id = "abcdefghijklmnopqrstuvwxyz";
        assert_eq!(h.read(id), Ok(Some(vec![])));
        assert!(h.write(id, b"a|i:1;"));
        let path = dir.join("a").join("b").join(format!("sess_{id}"));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "a|i:1;");
        assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o7777, 0o700);
        assert_eq!(h.read(id), Ok(Some(b"a|i:1;".to_vec())));
        assert!(h.validate_id(id));
        assert!(h.read("short").is_err());
        // an old file is an expired session, and gc() removes it
        let old = std::time::SystemTime::now() - std::time::Duration::from_secs(2000);
        std::fs::File::options().write(true).open(&path).unwrap().set_modified(old).unwrap();
        assert_eq!(h.read(id), Ok(Some(vec![])));
        assert!(!h.validate_id(id));
        assert_eq!(h.gc(0), Some(1));
        assert!(!path.exists());
        assert!(h.update_timestamp(id, b""));
        assert!(path.exists());
        assert!(h.destroy(id));
        assert!(!path.exists());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn safe_messages() {
        assert_eq!(FileSessionHandler::get_safe_exception_message("x sess_abc-1,2 y", None), "x sess_<session_id> y");
        assert_eq!(FileSessionHandler::get_safe_exception_message("x abc y", Some("abc")), "x <session_id> y");
        assert_eq!(FileSessionHandler::ensure_value_is_octal("600"), 0o600);
    }
}
