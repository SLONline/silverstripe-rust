//! `SilverStripe\Core\Path` – joining and normalising file system paths

use super::convert::slashes;

/// `SilverStripe\Core\Path`: path joining and normalising.
pub struct Path;

impl Path {
    /// Path::TRIM_CHARS
    pub const TRIM_CHARS: &'static [char] = &[' ', '/', '\\'];

    /// join(...$parts): the non-empty parts (`0` kept), trimmed, joined and normalised
    pub fn join(parts: &[&str]) -> Result<String, String> {
        let parts: Vec<&str> = parts.iter().filter(|p| !p.is_empty()).map(|p| p.trim()).filter(|p| !p.is_empty()).collect();
        let full = Self::normalise(&parts.join("/"), false);
        if full == ".." || full.ends_with("/..") || full.contains("../") {
            return Err("Can not collapse relative folders".into());
        }
        if full.is_empty() {
            return Ok("/".into());
        }
        Ok(full)
    }

    /// normalise($path, $relative = false): one separator, no trailing (or, relative, leading) slash
    pub fn normalise(path: &str, relative: bool) -> String {
        let path = slashes(path, "/", true);
        let path = path.trim();
        if relative {
            path.trim_matches(Self::TRIM_CHARS).to_string()
        } else {
            path.trim_end_matches(Self::TRIM_CHARS).to_string()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn join_and_normalise() {
        assert_eq!(Path::join(&["/a/", "b", "", "0", "c/"]).unwrap(), "/a/b/0/c");
        assert_eq!(Path::join(&[""]).unwrap(), "/");
        assert!(Path::join(&["a", "../b"]).is_err());
        assert_eq!(Path::normalise("\\x//y/", true), "x/y");
    }
}
