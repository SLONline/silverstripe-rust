//! `SilverStripe\Assets\FilenameParsing\FileIDHelper` – FilenameParsing: ParsedFileID, NaturalFileIDHelper, HashFileIDHelper (AbstractFileIDHelper).

/// `FileIDHelper::VARIANT_SEPARATOR`
pub const VARIANT_SEPARATOR: &str = "__";
/// `AbstractFileIDHelper::EXTENSION_REWRITE_VARIANT`
pub const EXTENSION_REWRITE_VARIANT: &str = "ExtRewrite";
/// `HashFileIDHelper::HASH_TRUNCATE_LENGTH`
pub const HASH_TRUNCATE_LENGTH: usize = 10;

/// ParsedFileID (Filename, Hash, Variant, FileID)
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ParsedFileId {
    /// `Filename`
    pub filename: String,
    /// `Hash`
    pub hash: String,
    /// `Variant`
    pub variant: String,
    /// `FileID` (empty until built or parsed)
    pub file_id: String,
}

impl ParsedFileId {
    /// A parsed file ID without a FileID.
    pub fn new(filename: &str, hash: &str, variant: &str) -> Self {
        ParsedFileId { filename: filename.into(), hash: hash.into(), variant: variant.into(), file_id: String::new() }
    }
}

/// The FileIDHelper that builds the file ID.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Helper {
    /// NaturalFileIDHelper: `folder/name__variant.ext`
    Natural,
    /// HashFileIDHelper: `folder/hash/name__variant.ext`
    Hash,
}

fn truncate(hash: &str) -> &str {
    &hash[..hash.len().min(HASH_TRUNCATE_LENGTH)]
}

/// AbstractFileIDHelper::cleanFilename()
pub fn clean_filename(filename: &str) -> String {
    let f = filename.replace('\\', "/");
    let mut out = String::with_capacity(f.len());
    let mut run = 0;
    for c in f.chars() {
        if c == '_' {
            run += 1;
            if run == 1 {
                out.push('_');
            }
        } else {
            run = 0;
            out.push(c);
        }
    }
    out
}

/// PHP dirname() for relative asset paths ("." when there is none)
fn dirname(path: &str) -> &str {
    let p = path.trim_end_matches('/');
    match p.rfind('/') {
        Some(0) => "/",
        Some(i) => &p[..i],
        None => ".",
    }
}

fn basename(path: &str) -> &str {
    let p = path.trim_end_matches('/');
    p.rsplit('/').next().unwrap_or("")
}

/// Convert::base64url_decode() of a JSON array of strings (ExtRewrite variant arguments)
fn ext_rewrite_args(b64: &str) -> Option<Vec<String>> {
    let s = b64.replace('~', "+").replace('_', "/");
    let bytes = crate::image::base64_decode(&s)?;
    match serde_json::from_slice::<serde_json::Value>(&bytes).ok()? {
        serde_json::Value::Array(a) => Some(a.iter().map(|v| v.as_str().map(str::to_string).unwrap_or_else(|| v.to_string())).collect()),
        _ => None,
    }
}

/// AbstractFileIDHelper::swapExtension() – `ext_index` 0 = original, 1 = variant extension
pub fn swap_extension(filename: &str, variant: &str, ext_index: usize) -> String {
    if variant.is_empty() {
        return filename.to_string();
    }
    let base = basename(filename);
    let Some(dot) = base.rfind('.') else { return filename.to_string() };
    let dir = dirname(filename);
    let dir = if dir == "." { "" } else { dir };
    let without_ext = if dir.is_empty() { base[..dot].to_string() } else { format!("{dir}/{}", &base[..dot]) };
    let mut extension = base[dot + 1..].to_string();
    for sub in variant.split('_').rev() {
        if let Some(b64) = sub.strip_prefix(EXTENSION_REWRITE_VARIANT).filter(|b| !b.is_empty()) {
            if let Some(e) = ext_rewrite_args(b64).and_then(|a| a.get(ext_index).cloned()) {
                extension = e;
            }
            break;
        }
    }
    format!("{without_ext}.{extension}")
}

/// AbstractFileIDHelper::buildFileID(); `None` when the helper needs a hash and there is none
pub fn build_file_id(helper: Helper, filename: &str, hash: &str, variant: &str, clean: bool) -> Option<String> {
    if helper == Helper::Hash && hash.is_empty() {
        return None;
    }
    let mut filename = if clean { clean_filename(filename) } else { filename.to_string() };
    if !variant.is_empty() {
        filename = swap_extension(&filename, variant, 1);
    }
    let mut name = basename(&filename).to_string();
    let mut extension = None;
    if let Some(pos) = name.find('.') {
        extension = Some(name[pos..].to_string());
        name.truncate(pos);
    }
    let mut file_id = match helper {
        Helper::Natural => name,
        Helper::Hash => format!("{}/{name}", truncate(hash)),
    };
    let dir = dirname(&filename).trim_start_matches('.');
    if !dir.is_empty() {
        file_id = format!("{dir}/{file_id}");
    }
    if !variant.is_empty() {
        file_id.push_str(VARIANT_SEPARATOR);
        file_id.push_str(variant);
    }
    if let Some(e) = extension {
        file_id.push_str(&e);
    }
    Some(file_id)
}

/// buildFileID() of the helper for a parsed file ID.
pub fn build(helper: Helper, p: &ParsedFileId) -> Option<String> {
    build_file_id(helper, &p.filename, &p.hash, &p.variant, true)
}

/// NaturalFileIDHelper / HashFileIDHelper ::parseFileID()
pub fn parse_file_id(helper: Helper, file_id: &str) -> Option<ParsedFileId> {
    // (?<folder>([^/]+/)*)
    let (folder, rest) = match file_id.rfind('/') {
        Some(i) => (&file_id[..=i], &file_id[i + 1..]),
        None => ("", file_id),
    };
    if !folder.is_empty() && folder.strip_suffix('/').unwrap_or(folder).split('/').any(|s| s.is_empty()) {
        return None;
    }
    let (folder, hash) = match helper {
        Helper::Natural => (folder.to_string(), String::new()),
        Helper::Hash => {
            // (?<hash>[a-f0-9]{10})/ is the last folder segment
            let f = folder.trim_end_matches('/');
            let (parent, h) = match f.rfind('/') {
                Some(i) => (&f[..=i], &f[i + 1..]),
                None => ("", f),
            };
            if h.len() != HASH_TRUNCATE_LENGTH || !h.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) {
                return None;
            }
            (parent.to_string(), h.to_string())
        }
    };
    // (?<basename>((?<!__)[^/.])+)(__(?<variant>[^.]+))?(?<extension>(\..+)*)
    let (stem, extension) = match rest.find('.') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, ""),
    };
    if extension.len() == 1 {
        return None;
    }
    let (basename, variant) = match stem.find(VARIANT_SEPARATOR) {
        Some(i) => (&stem[..i], &stem[i + 2..]),
        None => (stem, ""),
    };
    if basename.is_empty() || (stem.contains(VARIANT_SEPARATOR) && variant.is_empty()) {
        return None;
    }
    if helper == Helper::Natural && folder.contains("_resampled") {
        return None;
    }
    let mut filename = format!("{folder}{basename}{extension}");
    if !variant.is_empty() {
        filename = swap_extension(&filename, variant, 0);
    }
    Some(ParsedFileId { filename, hash, variant: variant.to_string(), file_id: file_id.to_string() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_ids() {
        assert_eq!(build_file_id(Helper::Natural, "Uploads/photo.jpg", "", "", true).unwrap(), "Uploads/photo.jpg");
        assert_eq!(
            build_file_id(Helper::Hash, "Uploads/photo.jpg", "b8188976e0bb1234", "FillWzEwMCw4MF0", true).unwrap(),
            "Uploads/b8188976e0/photo__FillWzEwMCw4MF0.jpg"
        );
        assert_eq!(build_file_id(Helper::Natural, "a__b.tar.gz", "", "V", true).unwrap(), "a_b__V.tar.gz");
        assert_eq!(build_file_id(Helper::Natural, "error-404.html", "", "", true).unwrap(), "error-404.html");
    }

    #[test]
    fn parse_ids() {
        let p = parse_file_id(Helper::Hash, "Uploads/2d88ec3379/prot-members__ResizedImageWzEyMCwxMjBd.png").unwrap();
        assert_eq!((p.filename.as_str(), p.hash.as_str(), p.variant.as_str()), ("Uploads/prot-members.png", "2d88ec3379", "ResizedImageWzEyMCwxMjBd"));
        assert!(parse_file_id(Helper::Hash, "Uploads/prot-members.png").is_none());
        let n = parse_file_id(Helper::Natural, "Uploads/photo__FillWzEwMCw4MF0.jpg").unwrap();
        assert_eq!((n.filename.as_str(), n.variant.as_str()), ("Uploads/photo.jpg", "FillWzEwMCw4MF0"));
    }
}
