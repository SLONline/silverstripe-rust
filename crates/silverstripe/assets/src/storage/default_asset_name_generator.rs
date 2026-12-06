//! `SilverStripe\Assets\Storage\DefaultAssetNameGenerator` – candidate names for a file whose name is
//! taken: the original, then `name-v2.ext`, `name-v3.ext` … (100 tries, then an md5 of the time).

use md5::{Digest, Md5};

/// DefaultAssetNameGenerator.version_prefix
pub const VERSION_PREFIX: &str = "-v";
const MAX: i64 = 100;

/// `SilverStripe\Assets\Storage\DefaultAssetNameGenerator`
pub struct DefaultAssetNameGenerator {
    filename: String,
    directory: String,
    name: String,
    extension: String,
    version: i64,
    padding: usize,
    first: i64,
}

impl DefaultAssetNameGenerator {
    /// A generator for the file name.
    pub fn new(filename: &str) -> Self {
        // Normalise filename slashes to `/`
        let mut f = String::new();
        let mut prev_slash = false;
        for c in filename.chars() {
            let slash = c == '/' || c == '\\';
            if !(slash && prev_slash) {
                f.push(if slash { '/' } else { c });
            }
            prev_slash = slash;
        }
        let filename = f.trim_matches('/').to_string();
        let directory = match filename.rfind('/') {
            Some(i) => filename[..i].to_string(),
            None => String::new(),
        };
        let base = filename.clone();
        let base = base.rsplit('/').next().unwrap_or("");
        // split at the first period, not the last
        let (name, extension) = match base.find('.') {
            Some(i) => (&base[..i], &base[i..]),
            None => (base, ""),
        };
        // Extract version prefix if already applied to this file
        let (mut first, mut padding, mut stem) = (1, 0, name.to_string());
        if let Some(pos) = name.rfind(VERSION_PREFIX) {
            let (n, v) = (&name[..pos], &name[pos + VERSION_PREFIX.len()..]);
            if !n.is_empty() && !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit()) {
                first = v.parse().unwrap_or(1);
                stem = n.to_string();
                if v.starts_with('0') {
                    padding = v.len();
                }
            }
        }
        DefaultAssetNameGenerator { filename, directory, name: stem, extension: extension.into(), version: first, padding, first }
    }

    fn current(&self) -> String {
        if self.version == self.first {
            return self.filename.clone();
        }
        let version = if self.version >= MAX + self.first - 1 {
            let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
            let h: String = Md5::digest(t.to_string().as_bytes()).iter().map(|b| format!("{b:02x}")).collect();
            h[..10].to_string()
        } else if self.padding > 0 {
            format!("{:0>width$}", self.version, width = self.padding)
        } else {
            self.version.to_string()
        };
        let f = format!("{}{VERSION_PREFIX}{version}{}", self.name, self.extension);
        if self.directory.is_empty() {
            f
        } else {
            format!("{}/{f}", self.directory)
        }
    }
}

impl Iterator for DefaultAssetNameGenerator {
    type Item = String;
    fn next(&mut self) -> Option<String> {
        if self.version >= MAX + self.first {
            return None;
        }
        let c = self.current();
        self.version += 1;
        Some(c)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        let g: Vec<String> = DefaultAssetNameGenerator::new("Uploads/my.file-v09.tar.gz").take(3).collect();
        assert_eq!(g, ["Uploads/my.file-v09.tar.gz", "Uploads/my-v2.file-v09.tar.gz", "Uploads/my-v3.file-v09.tar.gz"]);
        let g: Vec<String> = DefaultAssetNameGenerator::new("doc-v09.pdf").take(2).collect();
        assert_eq!(g, ["doc-v09.pdf", "doc-v10.pdf"]);
    }
}
