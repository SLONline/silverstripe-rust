//! `SilverStripe\Core\Manifest\ClassManifestErrorHandler` – a parse error of a manifest file names
//! the file: `"<message> in <path>"`, thrown on.

use std::path::{Path, PathBuf};

/// `ClassManifestErrorHandler`: adds the file path to a manifest parse error.
pub struct ClassManifestErrorHandler {
    /// protected $pathname
    pathname: PathBuf,
}

impl ClassManifestErrorHandler {
    /// __construct($pathname)
    pub fn new(pathname: &Path) -> ClassManifestErrorHandler {
        ClassManifestErrorHandler { pathname: pathname.to_path_buf() }
    }

    /// handleError(Error $error): the raw message with the file, rethrown
    pub fn handle_error(&self, raw_message: &str) -> Result<(), String> {
        Err(format!("{raw_message} in {}", self.pathname.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_the_file() {
        let h = ClassManifestErrorHandler::new(Path::new("/a/B.php"));
        assert_eq!(h.handle_error("Syntax error, unexpected '}'").unwrap_err(), "Syntax error, unexpected '}' in /a/B.php");
    }
}
