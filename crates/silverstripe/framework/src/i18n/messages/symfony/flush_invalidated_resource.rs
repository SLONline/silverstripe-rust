//! SilverStripe\i18n\Messages\Symfony\FlushInvalidatedResource – a catalogue is fresh until the next
//! flush, which touches the canary file `TEMP_PATH/catalog.i18n_canary`

use std::path::{Path, PathBuf};

/// `FlushInvalidatedResource`: a catalogue resource that stays fresh until the next flush (canary file).
#[derive(Clone, Debug, Default)]
pub struct FlushInvalidatedResource;

impl std::fmt::Display for FlushInvalidatedResource {
    /// __toString(): md5(__CLASS__)
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let class = "SilverStripe\\i18n\\Messages\\Symfony\\FlushInvalidatedResource";
        let hash: String = <md5::Md5 as md5::Digest>::digest(class.as_bytes()).iter().map(|b| format!("{b:02x}")).collect();
        f.write_str(&hash)
    }
}

impl FlushInvalidatedResource {
    /// isFresh($timestamp): the canary is older than the catalogue
    pub fn is_fresh(&self, timestamp: i64, temp_path: &Path) -> bool {
        let canary = Self::canary(temp_path);
        if let Ok(meta) = std::fs::metadata(&canary) {
            let mtime = meta.modified().ok().and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs() as i64).unwrap_or(0);
            return mtime < timestamp;
        }
        // rebuild canary
        Self::touch(temp_path);
        false
    }

    /// flush(): mark the canary as dirty
    pub fn flush(temp_path: &Path) {
        Self::touch(temp_path);
    }

    /// canary()
    fn canary(temp_path: &Path) -> PathBuf {
        temp_path.join("catalog.i18n_canary")
    }

    /// touch()
    fn touch(temp_path: &Path) {
        let canary = Self::canary(temp_path);
        let _ = std::fs::OpenOptions::new().create(true).append(true).open(&canary);
        let _ = std::fs::File::options().append(true).open(&canary).and_then(|f| f.set_modified(std::time::SystemTime::now()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canary() {
        let dir = std::env::temp_dir().join(format!("fir-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let r = FlushInvalidatedResource;
        assert_eq!(r.to_string().len(), 32);
        // no canary: rebuilt, not fresh
        assert!(!r.is_fresh(i64::MAX, &dir));
        assert!(r.is_fresh(i64::MAX, &dir));
        assert!(!r.is_fresh(0, &dir));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
