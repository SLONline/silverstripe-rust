//! SilverStripe\i18n\Messages\Writer – saves a master string table of a module

use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

/// `Writer`: saves the master string table of a module for a locale.
pub trait Writer {
    /// write($messages, $locale, $path): `$path` is the module directory; returns the file written
    fn write(&self, messages: &Map<String, Value>, locale: &str, path: &Path) -> Option<PathBuf>;
}
