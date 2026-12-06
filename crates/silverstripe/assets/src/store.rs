//! `SilverStripe\Assets\Flysystem\FlysystemAssetStore` – FlysystemAssetStore: the public (`public/assets`) and protected (`public/assets/.protected`) stores,
//! FileIDHelperResolutionStrategy, Sha1FileHashingService, session grants and ProtectedFileController responses.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::SystemTime;

use sea_query::{Alias, Expr, ExprTrait, Query};
use sha1::{Digest, Sha1};

use crate::file_id::{build, build_file_id, parse_file_id, Helper, ParsedFileId};
use framework::orm::{get_i64, get_str, DataStore, Stage};

/// `FlysystemAssetStore::GRANTS_SESSION`
pub const GRANTS_SESSION: &str = "AssetStore_Grants";

/// The store of a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Visibility {
    /// The public store (`public/assets`).
    Public,
    /// The protected store (`public/assets/.protected`).
    Protected,
}

/// The asset store of one installation
#[derive(Clone, Debug)]
pub struct AssetStore {
    /// The public store root.
    pub public: PathBuf,
    /// The protected store root.
    pub protected: PathBuf,
}

thread_local! {
    /// File IDs granted during the current request (`AssetStore::grant()`), written to the session
    /// `AssetStore_Grants` by the controller after rendering (requests run on one blocking thread).
    static GRANTS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

/// Take the grants collected while handling the current request
pub fn take_grants() -> Vec<String> {
    GRANTS.with(|g| std::mem::take(&mut *g.borrow_mut()))
}

/// Sha1FileHashingService::computeFromFile() with a (path, mtime, size) keyed cache
pub fn sha1_of(path: &Path) -> Option<String> {
    static CACHE: OnceLock<Mutex<HashMap<PathBuf, (SystemTime, u64, String)>>> = OnceLock::new();
    let meta = std::fs::metadata(path).ok().filter(|m| m.is_file())?;
    let key = (meta.modified().ok()?, meta.len());
    let cache = CACHE.get_or_init(Default::default);
    if let Some((t, l, h)) = cache.lock().unwrap().get(path) {
        if (*t, *l) == key {
            return Some(h.clone());
        }
    }
    let mut f = std::fs::File::open(path).ok()?;
    let mut hasher = Sha1::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = std::io::Read::read(&mut f, &mut buf).ok()?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let h: String = hasher.finalize().iter().map(|b| format!("{b:02x}")).collect();
    cache.lock().unwrap().insert(path.to_path_buf(), (key.0, key.1, h.clone()));
    Some(h)
}

/// Sha1FileHashingService::compare() – one hash is a prefix of the other
pub fn hash_compare(a: &str, b: &str) -> bool {
    !a.is_empty() && !b.is_empty() && (a.starts_with(b) || b.starts_with(a))
}

/// A response of the protected file controller
#[derive(Debug, PartialEq)]
pub enum AssetResponse {
    /// stream the file (absolute path) with these headers
    File {
        /// absolute path of the file
        path: PathBuf,
        /// response headers
        headers: Vec<(&'static str, String)>,
    },
    /// redirect to a public URL with 301/302
    Redirect {
        /// 301 or 302
        code: u16,
        /// the `Location` URL
        location: String,
    },
    /// error response with an empty body (denied / missing) – rendered by the error formatter
    Error(u16),
}

impl AssetStore {
    /// ASSETS_PATH = public/assets, protected store = SS_PROTECTED_ASSETS_PATH or ASSETS_PATH/.protected
    pub fn new(base: &Path) -> AssetStore {
        let public = Self::public_root(base);
        let protected = std::env::var("SS_PROTECTED_ASSETS_PATH")
            .ok()
            .filter(|p| !p.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| public.join(".protected"));
        // the Injector creates both filesystems with the store; their adapters write the server
        // configuration files (AssetAdapter::configureServer())
        crate::flysystem::public_asset_adapter::PublicAssetAdapter::configure_server(&public, false);
        crate::flysystem::protected_asset_adapter::ProtectedAssetAdapter::configure_server(&protected, false);
        AssetStore { public, protected }
    }

    /// ASSETS_PATH: the root of the public filesystem (also of the GeneratedAssetHandler)
    pub fn public_root(base: &Path) -> PathBuf {
        // SS_RUST_ASSETS_PATH: test hook only (tools/image-compare.sh regenerates variants into a scratch store)
        std::env::var("SS_RUST_ASSETS_PATH")
            .ok()
            .filter(|p| !p.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| base.join("public").join("assets"))
    }

    /// The root of the store.
    pub fn root(&self, v: Visibility) -> &Path {
        match v {
            Visibility::Public => &self.public,
            Visibility::Protected => &self.protected,
        }
    }

    /// The path of a file ID in the store.
    pub fn path(&self, v: Visibility, file_id: &str) -> PathBuf {
        self.root(v).join(file_id)
    }

    /// Flysystem `has()` – file or directory
    fn has(&self, v: Visibility, file_id: &str) -> bool {
        !file_id.is_empty() && self.path(v, file_id).exists()
    }

    /// Resolution strategy: (default helper, resolution helpers, versioned stage)
    fn strategy(v: Visibility) -> (Helper, &'static [Helper], Stage) {
        match v {
            Visibility::Public => (Helper::Natural, &[Helper::Hash, Helper::Natural], Stage::Live),
            Visibility::Protected => (Helper::Hash, &[Helper::Hash], Stage::Draft),
        }
    }

    fn compute_hash(&self, v: Visibility, file_id: &str) -> Option<String> {
        sha1_of(&self.path(v, file_id))
    }

    /// findHashOf(): hash of the main file (variant stripped) as `helper` lays it out
    fn find_hash_of(&self, v: Visibility, helper: Helper, p: &ParsedFileId) -> Option<String> {
        let id = build_file_id(helper, &p.filename, &p.hash, "", false)?;
        if !self.has(v, &id) {
            return None;
        }
        self.compute_hash(v, &id)
    }

    fn validate_hash(&self, v: Visibility, helper: Helper, p: &ParsedFileId) -> bool {
        if p.hash.is_empty() {
            return true;
        }
        self.find_hash_of(v, helper, p).is_some_and(|h| hash_compare(&h, &p.hash))
    }

    /// `File::get()->filter(['FileFilename:case' => $f, 'FileVariant' => null])->column('FileHash')` in a stage
    fn db_hash(db: Option<&DataStore>, stage: Stage, filename: &str) -> Option<String> {
        let db = db?;
        let t = Alias::new(format!("File{}", stage.suffix()));
        let q = Query::select()
            .column(Alias::new("FileHash"))
            .from(t)
            .and_where(Expr::cust_with_values("BINARY `FileFilename` = ?", [filename]))
            .and_where(Expr::col(Alias::new("FileVariant")).is_null())
            .limit(1)
            .to_owned();
        db.rows(&q).first().and_then(|r| get_str(r, "FileHash"))
    }

    /// FileIDHelperResolutionStrategy::searchForTuple()
    pub fn search_for_tuple(&self, v: Visibility, tuple: &ParsedFileId, strict: bool, db: Option<&DataStore>) -> Option<(ParsedFileId, Helper)> {
        let (default, helpers, stage) = Self::strategy(v);
        let mut p = tuple.clone();
        let enforce_hash = strict && !p.hash.is_empty();
        if p.hash.is_empty() {
            if let Some(h) = Self::db_hash(db, stage, &p.filename) {
                p.hash = h;
            }
        }
        let order = std::iter::once(default).chain(helpers.iter().copied().filter(|h| *h != default));
        for helper in order {
            let Some(file_id) = build_file_id(helper, &p.filename, &p.hash, &p.variant, false) else { continue };
            if self.has(v, &file_id) {
                if enforce_hash && !self.validate_hash(v, helper, &p) {
                    continue;
                }
                if p.hash.is_empty() {
                    if let Some(full) = self.find_hash_of(v, helper, &p) {
                        p.hash = full;
                    }
                }
                p.file_id = file_id;
                return Some((p, helper));
            }
        }
        None
    }

    /// FlysystemAssetStore::applyToFileOnFilesystem()
    fn apply<T>(&self, p: &ParsedFileId, strict: bool, db: Option<&DataStore>, mut f: impl FnMut(&ParsedFileId, Helper, Visibility) -> Option<T>) -> Option<T> {
        for v in [Visibility::Public, Visibility::Protected] {
            let (default, _, _) = Self::strategy(v);
            let Some(file_id) = build(default, p) else { continue };
            if self.has(v, &file_id) {
                if !p.hash.is_empty() {
                    let Some(main) = build_file_id(default, &p.filename, &p.hash, "", true) else { continue };
                    if !self.has(v, &main) {
                        continue;
                    }
                    match self.compute_hash(v, &main) {
                        Some(h) if hash_compare(&h, &p.hash) => {}
                        _ => continue,
                    }
                }
                let mut found = p.clone();
                found.file_id = file_id;
                if let Some(r) = f(&found, default, v) {
                    return Some(r);
                }
            }
        }
        for v in [Visibility::Public, Visibility::Protected] {
            if let Some((found, helper)) = self.search_for_tuple(v, p, strict, db) {
                if let Some(r) = f(&found, helper, v) {
                    return Some(r);
                }
            }
        }
        None
    }

    /// FlysystemAssetStore::exists()
    pub fn exists(&self, filename: &str, hash: &str, variant: &str) -> bool {
        if filename.is_empty() || hash.is_empty() {
            return false;
        }
        self.apply(&ParsedFileId::new(filename, hash, variant), true, None, |found, helper, v| {
            let main = build_file_id(helper, &found.filename, &found.hash, "", true)?;
            if !self.has(v, &main) {
                return None;
            }
            let h = self.compute_hash(v, &main)?;
            hash_compare(&h, hash).then_some(())
        })
        .is_some()
    }

    /// Where an existing file (with optional variant) lives: (file ID, visibility, helper)
    pub fn locate(&self, filename: &str, hash: &str, variant: &str) -> Option<(String, Visibility, Helper)> {
        self.apply(&ParsedFileId::new(filename, hash, variant), true, None, |found, helper, v| Some((found.file_id.clone(), v, helper)))
    }

    /// FlysystemAssetStore::getVisibility()
    pub fn visibility(&self, filename: &str, hash: &str) -> Option<Visibility> {
        self.locate(filename, hash, "").map(|l| l.1)
    }

    /// PublicAssetAdapter::getPublicUrl() / ProtectedAssetAdapter::getProtectedUrl()
    pub fn url_for(file_id: &str) -> String {
        format!("/assets/{}", file_id.trim_start_matches('/'))
    }

    /// FlysystemAssetStore::getAsURL()
    pub fn get_as_url(&self, filename: &str, hash: &str, variant: &str, grant: bool) -> String {
        let tuple = ParsedFileId::new(filename, hash, variant);
        if let Some((p, _)) = self.search_for_tuple(Visibility::Public, &tuple, true, None) {
            return Self::url_for(&p.file_id);
        }
        if let Some((p, _)) = self.search_for_tuple(Visibility::Protected, &tuple, true, None) {
            if grant {
                self.grant(&p.filename, &p.hash);
            }
            return Self::url_for(&p.file_id);
        }
        let file_id = build(Helper::Natural, &tuple).unwrap_or_default();
        Self::url_for(&file_id)
    }

    /// FlysystemAssetStore::getFileID()
    fn get_file_id(&self, filename: &str, hash: &str) -> String {
        let p = ParsedFileId::new(filename, hash, "");
        self.apply(&p, true, None, |found, _, _| Some(found.file_id.clone()))
            .or_else(|| build(Helper::Hash, &p))
            .unwrap_or_default()
    }

    /// FlysystemAssetStore::grant() – recorded for the session of the current request
    pub fn grant(&self, filename: &str, hash: &str) {
        let id = self.get_file_id(filename, hash);
        GRANTS.with(|g| {
            let mut g = g.borrow_mut();
            if !g.contains(&id) {
                g.push(id);
            }
        });
    }

    /// FileIDHelperResolutionStrategy::stripVariant() for a file ID string of the protected store
    fn strip_variant(file_id: &str) -> Option<ParsedFileId> {
        let mut p = parse_file_id(Helper::Hash, file_id)?;
        p.variant.clear();
        p.file_id = build(Helper::Hash, &p)?;
        Some(p)
    }

    /// FlysystemAssetStore::isGranted()
    fn is_granted(&self, file_id: &str, granted: &[String], db: &DataStore) -> bool {
        let Some(p) = Self::strip_variant(file_id) else { return false };
        if p.file_id.is_empty() {
            return false;
        }
        if granted.iter().any(|g| *g == p.file_id) {
            return true;
        }
        if db.viewer.is_some() {
            // File::get()->filter(['FileFilename' => ...])->first() on the draft stage
            let q = Query::select()
                .column(Alias::new("ID"))
                .from(Alias::new("File"))
                .and_where(Expr::col(Alias::new("FileFilename")).eq(p.filename.as_str()))
                .order_by(Alias::new("ID"), sea_query::Order::Asc)
                .limit(1)
                .to_owned();
            if let Some(id) = db.rows(&q).first().map(|r| get_i64(r, "ID")) {
                return crate::File::by_id_in(db, Stage::Draft, id).is_some_and(|f| f.can_view_in(db, Stage::Draft));
            }
        }
        false
    }

    /// FileIDHelperResolutionStrategy::softResolveFileID() on the public store (Live stage)
    fn soft_resolve(&self, file_id: &str, db: &DataStore) -> Option<ParsedFileId> {
        // parseFileID(): the first resolution helper that understands the file ID
        let p = [Helper::Hash, Helper::Natural].iter().find_map(|h| parse_file_id(*h, file_id))?;
        let tuple = if !p.hash.is_empty() { Self::resolve_with_hash(&p, db)? } else { Self::resolve_hashless(&p, db)? };
        self.search_for_tuple(Visibility::Public, &tuple, false, Some(db)).map(|r| r.0)
    }

    fn live_file_by_name(db: &DataStore, filename: &str) -> Option<(i64, String, String)> {
        let q = Query::select()
            .columns([Alias::new("ID"), Alias::new("FileFilename"), Alias::new("FileHash")])
            .from(Alias::new("File_Live"))
            .and_where(Expr::cust_with_values("BINARY `FileFilename` = ?", [filename]))
            .order_by(Alias::new("ID"), sea_query::Order::Asc)
            .limit(1)
            .to_owned();
        db.rows(&q).first().map(|r| (get_i64(r, "ID"), get_str(r, "FileFilename").unwrap_or_default(), get_str(r, "FileHash").unwrap_or_default()))
    }

    fn resolve_with_hash(p: &ParsedFileId, db: &DataStore) -> Option<ParsedFileId> {
        let (id, filename, db_hash) = Self::live_file_by_name(db, &p.filename)?;
        if db_hash.starts_with(&p.hash) {
            return Some(p.clone());
        }
        let q = Query::select()
            .expr(Expr::cust("COUNT(*) AS `C`"))
            .from(Alias::new("File_Versions"))
            .and_where(Expr::col(Alias::new("RecordID")).eq(id))
            .and_where(Expr::col(Alias::new("FileHash")).like(format!("{}%", p.hash)))
            .and_where(Expr::col(Alias::new("FileHash")).not_like(db_hash.clone()))
            .and_where(Expr::col(Alias::new("WasPublished")).eq(1))
            .to_owned();
        let n = db.rows(&q).first().map(|r| get_i64(r, "C")).unwrap_or(0);
        (n > 0).then(|| ParsedFileId::new(&filename, &db_hash, &p.variant))
    }

    fn resolve_hashless(p: &ParsedFileId, db: &DataStore) -> Option<ParsedFileId> {
        let (_, _, hash) = Self::live_file_by_name(db, &p.filename)?;
        Some(ParsedFileId::new(&p.filename, &hash, &p.variant))
    }

    /// FlysystemAssetStore::getResponseFor() (ProtectedFileController::handleFile())
    pub fn response_for(&self, asset: &str, granted: &[String], db: &DataStore) -> AssetResponse {
        if self.has(Visibility::Public, asset) {
            return self.create_response_for(Visibility::Public, asset);
        }
        if self.has(Visibility::Protected, asset) && self.is_granted(asset, granted, db) {
            // resolveFileID() with the public strategy's helpers on the protected store, then canView()
            let resolved = [Helper::Hash, Helper::Natural].iter().find_map(|h| {
                let p = parse_file_id(*h, asset)?;
                self.search_for_tuple(Visibility::Protected, &p, true, Some(db))
            });
            if let Some((p, _)) = resolved {
                let can_view = self
                    .apply(&ParsedFileId::new(&p.filename, &p.hash, ""), true, None, |found, _, v| match v {
                        Visibility::Protected => self.is_granted(&found.file_id, granted, db).then_some(true),
                        Visibility::Public => Some(true),
                    })
                    .unwrap_or(false);
                if can_view {
                    return self.create_response_for(Visibility::Protected, asset);
                }
            }
        }
        if let Some(p) = self.soft_resolve(asset, db) {
            let permanent = build(Helper::Natural, &p).unwrap_or_default();
            let code = if p.file_id == permanent { 301 } else { 302 };
            return AssetResponse::Redirect { code, location: Self::url_for(&p.file_id) };
        }
        AssetResponse::Error(404)
    }

    /// FlysystemAssetStore::createResponseFor()
    fn create_response_for(&self, v: Visibility, file_id: &str) -> AssetResponse {
        let path = self.path(v, file_id);
        if path.is_dir() {
            return AssetResponse::Error(404);
        }
        let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        let mime = mime_type(&path);
        let disposition = if is_inline_mime(&mime) { "inline" } else { "attachment" };
        AssetResponse::File {
            path,
            headers: vec![
                ("content-length", size.to_string()),
                ("content-type", mime),
                ("cache-control", "private".into()),
                ("x-content-type-options", "nosniff".into()),
                ("content-security-policy", "default-src 'none'; sandbox".into()),
                ("content-disposition", disposition.into()),
            ],
        }
    }

    /// Write a generated variant next to its original (writeWithCallback with CONFLICT_USE_EXISTING);
    /// returns the variant's file ID.
    pub fn write_variant(&self, filename: &str, hash: &str, variant: &str, data: &[u8]) -> Option<(String, Visibility)> {
        let (_, v, helper) = self.locate(filename, hash, "")?;
        // generateVariantFileID(): the first resolution helper whose main file has the right hash
        let (_, helpers, _) = Self::strategy(v);
        let p = ParsedFileId::new(filename, hash, variant);
        let helper = helpers.iter().copied().find(|h| self.validate_hash(v, *h, &p)).unwrap_or(helper);
        let file_id = build(helper, &p)?;
        let target = self.path(v, &file_id);
        if !target.exists() {
            write_atomic(&target, data, v)?;
        }
        Some((file_id, v))
    }
}

impl AssetStore {
    /// FlysystemAssetStore::setFromLocalFile() / setFromStream() → writeWithCallback() of a main file (no
    /// variant): an existing copy of the file (same name and hash) keeps its store, otherwise the protected
    /// store (or the public one for `public`); a taken file ID is renamed (CONFLICT_RENAME) or overwritten.
    /// Returns the tuple (Filename, Hash).
    pub fn set_from_bytes(&self, data: &[u8], filename: &str, rename: bool, public: bool) -> Option<(String, String)> {
        if filename.is_empty() {
            return None;
        }
        let mut hasher = Sha1::new();
        hasher.update(data);
        let hash: String = hasher.finalize().iter().map(|b| format!("{b:02x}")).collect();
        let parsed = ParsedFileId::new(filename, &hash, "");
        // applyToFileOnFilesystem(): generateVariantFileID() of an existing main file with this hash
        let existing = [Visibility::Public, Visibility::Protected].into_iter().find_map(|v| {
            let (_, helpers, _) = Self::strategy(v);
            helpers.iter().copied().find(|h| self.validate_hash(v, *h, &parsed) && self.find_hash_of(v, *h, &parsed).is_some()).map(|h| (v, h))
        });
        let (v, helper) = existing.unwrap_or(if public { (Visibility::Public, Self::strategy(Visibility::Public).0) } else { (Visibility::Protected, Self::strategy(Visibility::Protected).0) });
        let target = build(helper, &parsed)?;
        let mut result = (parsed.filename.clone(), hash.clone());
        let mut file_id = target.clone();
        if rename && self.has(v, &target) {
            // fileGeneratorFor($fileID): the candidates of the file ID
            for candidate in crate::storage::default_asset_name_generator::DefaultAssetNameGenerator::new(&target) {
                if !self.has(v, &candidate) {
                    let p = parse_file_id(helper, &candidate)?;
                    result = (p.filename, hash.clone());
                    file_id = candidate;
                    break;
                }
            }
        }
        write_atomic(&self.path(v, &file_id), data, v)?;
        Some(result)
    }
}

/// Flysystem LocalFilesystemAdapter write with the AssetAdapter permissions (file public 0664, private 0600)
pub(crate) fn write_atomic(target: &Path, data: &[u8], v: Visibility) -> Option<()> {
    use std::os::unix::fs::PermissionsExt;
    let dir = target.parent()?;
    std::fs::create_dir_all(dir).ok()?;
    let tmp = dir.join(format!(".{}.tmp{}", target.file_name()?.to_string_lossy(), std::process::id()));
    std::fs::write(&tmp, data).ok()?;
    let mode = if v == Visibility::Public { 0o664 } else { 0o600 };
    let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(mode));
    std::fs::rename(&tmp, target).ok()
}

/// league/mime-type-detection (finfo for known signatures, then the extension map)
pub fn mime_type(path: &Path) -> String {
    let mut head = [0u8; 16];
    let n = std::fs::File::open(path).and_then(|mut f| std::io::Read::read(&mut f, &mut head)).unwrap_or(0);
    let h = &head[..n];
    let sniff = if h.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if h.starts_with(&[0xff, 0xd8, 0xff]) {
        Some("image/jpeg")
    } else if h.starts_with(b"GIF87a") || h.starts_with(b"GIF89a") {
        Some("image/gif")
    } else if h.len() >= 12 && &h[..4] == b"RIFF" && &h[8..12] == b"WEBP" {
        Some("image/webp")
    } else if h.starts_with(b"%PDF-") {
        Some("application/pdf")
    } else {
        None
    };
    if let Some(m) = sniff {
        return m.into();
    }
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "txt" => "text/plain",
        "html" | "htm" => "text/html",
        "css" => "text/css",
        "js" => "text/javascript",
        "json" => "application/json",
        "svg" => "image/svg+xml",
        "zip" => "application/zip",
        "doc" => "application/msword",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "xls" => "application/vnd.ms-excel",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "mp4" => "video/mp4",
        "mp3" => "audio/mpeg",
        "csv" => "text/csv",
        _ => "application/octet-stream",
    }
    .into()
}

/// FlysystemAssetStore::isInlineMime()
fn is_inline_mime(mime: &str) -> bool {
    let base = mime.split(';').next().unwrap_or("").trim().to_ascii_lowercase();
    if base.is_empty() || base == "image/svg+xml" {
        return false;
    }
    ["image/", "audio/", "video/"].iter().any(|p| base.starts_with(p)) || base == "application/pdf" || base == "text/plain"
}

/// The file IDs in the session's `AssetStore_Grants` array
pub fn session_grants(v: Option<&framework::php_serialize::PhpValue>) -> Vec<String> {
    use framework::php_serialize::{Key, PhpValue};
    match v {
        Some(PhpValue::Array(items)) => items
            .iter()
            .filter(|(_, v)| !matches!(v, PhpValue::Null | PhpValue::Bool(false)))
            .map(|(k, _)| match k {
                Key::Str(s) => s.clone(),
                Key::Int(i) => i.to_string(),
            })
            .collect(),
        _ => vec![],
    }
}

/// `$granted[$fileID] = true` for each new grant, keeping the existing order
pub fn merge_grants(existing: Option<&framework::php_serialize::PhpValue>, new: &[String]) -> framework::php_serialize::PhpValue {
    use framework::php_serialize::{Key, PhpValue};
    let mut items = match existing {
        Some(PhpValue::Array(a)) => a.clone(),
        _ => vec![],
    };
    for id in new {
        let key = match id.parse::<i64>() {
            Ok(i) if i.to_string() == *id => Key::Int(i),
            _ => Key::Str(id.clone()),
        };
        match items.iter_mut().find(|(k, _)| *k == key) {
            Some(item) => item.1 = PhpValue::Bool(true),
            None => items.push((key, PhpValue::Bool(true))),
        }
    }
    PhpValue::Array(items)
}

/// rawurldecode() of the request path
pub fn url_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// PHP dirname() of a file ID ("" when there is no folder)
fn id_dirname(file_id: &str) -> &str {
    match file_id.trim_end_matches('/').rfind('/') {
        Some(i) => &file_id[..i],
        None => "",
    }
}

/// FileIDHelper::lookForVariantIn()
fn look_for_variant_in(helper: Helper, p: &ParsedFileId) -> String {
    let folder = id_dirname(&p.filename);
    match helper {
        Helper::Natural => folder.to_string(),
        Helper::Hash => {
            let h = &p.hash[..p.hash.len().min(crate::file_id::HASH_TRUNCATE_LENGTH)];
            if folder.is_empty() {
                h.to_string()
            } else {
                format!("{folder}/{h}")
            }
        }
    }
}

/// FileIDHelper::isVariantOf()
fn is_variant_of(helper: Helper, file_id: &str, original: &ParsedFileId) -> bool {
    let Some(v) = parse_file_id(helper, file_id) else { return false };
    v.filename == original.filename
        && (helper == Helper::Natural || v.hash == original.hash[..original.hash.len().min(crate::file_id::HASH_TRUNCATE_LENGTH)])
}

/// Write operations of FlysystemAssetStore (copy, delete, publish, protect)
impl AssetStore {
    /// FileIDHelperResolutionStrategy::findVariants(): the main file and its variants, with file IDs
    pub fn find_variants(&self, v: Visibility, p: &ParsedFileId) -> Vec<ParsedFileId> {
        let (default, helpers, _) = Self::strategy(v);
        let mut list: Vec<Helper> = helpers.to_vec();
        if !list.contains(&default) {
            list.insert(0, default);
        }
        let resolvable: Vec<Helper> = list
            .into_iter()
            .filter(|h| build_file_id(*h, &p.filename, &p.hash, "", true).is_some_and(|id| self.has(v, &id)) && self.validate_hash(v, *h, p))
            .collect();
        let mut out = vec![];
        for helper in resolvable {
            let hash = if p.hash.is_empty() { self.find_hash_of(v, helper, p).unwrap_or_default() } else { p.hash.clone() };
            let folder = look_for_variant_in(helper, p);
            let dir = self.path(v, &folder);
            let Ok(entries) = std::fs::read_dir(&dir) else { continue };
            let mut names: Vec<String> = entries
                .filter_map(|e| e.ok())
                .filter(|e| e.file_type().is_ok_and(|t| !t.is_dir()))
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect();
            names.sort();
            let main = build_file_id(helper, &p.filename, &p.hash, "", true).unwrap_or_default();
            let mut main_processed = false;
            for name in names {
                let id = if folder.is_empty() { name } else { format!("{folder}/{name}") };
                if id == main {
                    main_processed = true;
                }
                if is_variant_of(helper, &id, p) {
                    if let Some(mut x) = parse_file_id(helper, &id) {
                        x.hash = hash.clone();
                        out.push(x);
                    }
                }
            }
            if !main_processed && self.has(v, &main) && is_variant_of(helper, &main, p) {
                if let Some(mut x) = parse_file_id(helper, &main) {
                    x.hash = hash.clone();
                    out.push(x);
                }
            }
        }
        out
    }

    /// FlysystemAssetStore::truncateDirectory(): remove empty folders up the tree (keep_empty_dirs false)
    fn truncate_directory(&self, v: Visibility, dirname: &str) {
        if dirname.is_empty() || dirname.trim_start_matches('.').is_empty() {
            return;
        }
        let path = self.path(v, dirname);
        let empty = match std::fs::read_dir(&path) {
            Ok(mut d) => d.next().is_none(),
            Err(_) => true,
        };
        if empty {
            let _ = std::fs::remove_dir(&path);
            self.truncate_directory(v, id_dirname(dirname));
        }
    }

    /// Flysystem copy/move into a store (directories created as needed)
    fn write_from(&self, from: &Path, v: Visibility, to_id: &str) -> bool {
        std::fs::read(from).ok().and_then(|data| write_atomic(&self.path(v, to_id), &data, v)).is_some()
    }

    /// FlysystemAssetStore::copy(): copy a file and its variants to a new name (in the store it is in);
    /// returns the new filename
    pub fn copy(&self, filename: &str, hash: &str, new_name: &str) -> Option<String> {
        if new_name == filename {
            return Some(filename.to_string());
        }
        self.apply(&ParsedFileId::new(filename, hash, ""), true, None, |found, _, v| {
            let (default, _, _) = Self::strategy(v);
            let new_name = crate::file_id::clean_filename(new_name);
            for variant in self.find_variants(v, found) {
                let mut to = variant.clone();
                to.filename = new_name.clone();
                let Some(to_id) = build(default, &to) else { continue };
                if variant.file_id != to_id && !self.has(v, &to_id) {
                    self.write_from(&self.path(v, &variant.file_id), v, &to_id);
                }
            }
            Some(new_name)
        })
    }

    /// FlysystemAssetStore::deleteFromFileStore()
    fn delete_from_file_store(&self, v: Visibility, p: &ParsedFileId) -> bool {
        let mut deleted = false;
        for variant in self.find_variants(v, p) {
            let _ = std::fs::remove_file(self.path(v, &variant.file_id));
            deleted = true;
        }
        self.truncate_directory(v, id_dirname(&p.file_id));
        deleted
    }

    /// FlysystemAssetStore::delete(): the file and its variants, in every store holding it
    pub fn delete(&self, filename: &str, hash: &str) -> bool {
        let mut deleted = false;
        self.apply(&ParsedFileId::new(filename, hash, ""), true, None, |found, _, v| -> Option<()> {
            deleted = self.delete_from_file_store(v, found) || deleted;
            None
        });
        deleted
    }

    /// FlysystemAssetStore::moveBetweenFileStore()
    fn move_between_file_store(&self, p: &ParsedFileId, from: Visibility, to: Visibility) {
        let (to_default, _, _) = Self::strategy(to);
        let mut dirs: Vec<String> = vec![];
        for variant in self.find_variants(from, p) {
            let Some(to_id) = build(to_default, &variant) else { continue };
            let from_path = self.path(from, &variant.file_id);
            if self.write_from(&from_path, to, &to_id) {
                let _ = std::fs::remove_file(&from_path);
            }
            let d = id_dirname(&variant.file_id).to_string();
            if !dirs.contains(&d) {
                dirs.push(d);
            }
        }
        for d in dirs {
            self.truncate_directory(from, &d);
        }
    }

    /// FlysystemAssetStore::publish()
    pub fn publish(&self, filename: &str, hash: &str) {
        if self.visibility(filename, hash) == Some(Visibility::Public) {
            return;
        }
        self.move_between_file_store(&ParsedFileId::new(filename, hash, ""), Visibility::Protected, Visibility::Public);
    }

    /// FlysystemAssetStore::swapPublish(): publish, stashing a different public file of the same name (and its
    /// variants) into the protected store under `.swap/` and moving it back to the protected store afterwards
    pub fn swap_publish(&self, filename: &str, hash: &str) {
        if self.visibility(filename, hash) == Some(Visibility::Public) {
            return;
        }
        let p = ParsedFileId::new(filename, hash, "");
        let (to_default, to_helpers, _) = Self::strategy(Visibility::Public);
        let (from_default, _, _) = Self::strategy(Visibility::Protected);
        let mut swap_files: Vec<String> = vec![];
        let mut dirs: Vec<String> = vec![];
        if let Some(swap_id) = build(to_default, &p).filter(|id| self.has(Visibility::Public, id)) {
            // $toStrategy->resolveFileID($swapFileIDStr, $to)
            let resolved = to_helpers
                .iter()
                .filter_map(|h| parse_file_id(*h, &swap_id))
                .find_map(|parsed| self.search_for_tuple(Visibility::Public, &parsed, true, None).map(|t| t.0));
            if let Some(swap) = resolved {
                for variant in self.find_variants(Visibility::Public, &swap) {
                    let Some(from_id) = build(from_default, &variant) else { continue };
                    let to_path = self.path(Visibility::Public, &variant.file_id);
                    self.write_from(&to_path, Visibility::Protected, &format!(".swap/{from_id}"));
                    let _ = std::fs::remove_file(&to_path);
                    let d = id_dirname(&variant.file_id).to_string();
                    if !dirs.contains(&d) {
                        dirs.push(d);
                    }
                    swap_files.push(from_id);
                }
            }
        }
        for d in dirs {
            self.truncate_directory(Visibility::Public, &d);
        }
        self.move_between_file_store(&p, Visibility::Protected, Visibility::Public);
        for id in swap_files {
            let from = self.path(Visibility::Protected, &format!(".swap/{id}"));
            let to = self.path(Visibility::Protected, &id);
            if let Some(parent) = to.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = std::fs::rename(&from, &to);
        }
        let _ = std::fs::remove_dir_all(self.path(Visibility::Protected, ".swap"));
    }

    /// FlysystemAssetStore::protect()
    pub fn protect(&self, filename: &str, hash: &str) {
        if self.visibility(filename, hash) == Some(Visibility::Protected) {
            return;
        }
        self.move_between_file_store(&ParsedFileId::new(filename, hash, ""), Visibility::Public, Visibility::Protected);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sha1_hex(data: &[u8]) -> String {
        Sha1::digest(data).iter().map(|b| format!("{b:02x}")).collect()
    }

    /// swapPublish(): the protected file goes public, the public file of the same name is kept protected
    #[test]
    fn swap_publish() {
        let base = std::env::temp_dir().join(format!("ss-store-test-{}", std::process::id()));
        let assets = base.join("public/assets");
        let (old, new) = (b"old public".as_slice(), b"new draft".as_slice());
        let (h_old, h_new) = (sha1_hex(old), sha1_hex(new));
        std::fs::create_dir_all(assets.join("Uploads")).unwrap();
        std::fs::write(assets.join("Uploads/a.txt"), old).unwrap();
        let prot = assets.join(format!(".protected/Uploads/{}", &h_new[..10]));
        std::fs::create_dir_all(&prot).unwrap();
        std::fs::write(prot.join("a.txt"), new).unwrap();

        let store = AssetStore::new(&base);
        store.swap_publish("Uploads/a.txt", &h_new);
        assert_eq!(std::fs::read(assets.join("Uploads/a.txt")).unwrap(), new);
        assert_eq!(std::fs::read(assets.join(format!(".protected/Uploads/{}/a.txt", &h_old[..10]))).unwrap(), old);
        assert!(!prot.exists());
        assert!(!assets.join(".protected/.swap").exists());
        assert_eq!(store.visibility("Uploads/a.txt", &h_old), Some(Visibility::Protected));
        assert_eq!(store.visibility("Uploads/a.txt", &h_new), Some(Visibility::Public));
        std::fs::remove_dir_all(&base).unwrap();
    }
}
