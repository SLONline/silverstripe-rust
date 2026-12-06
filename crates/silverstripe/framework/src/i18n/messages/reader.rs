//! SilverStripe\i18n\Messages\Reader – reads the messages of a locale from a file

use std::path::Path;

use serde_json::{Map, Value};

/// `Reader`: reads the messages of a locale from a file.
pub trait Reader {
    /// read($locale, $path): `class.key` => message (string or plural array)
    fn read(&self, locale: &str, path: &Path) -> Map<String, Value>;
}
