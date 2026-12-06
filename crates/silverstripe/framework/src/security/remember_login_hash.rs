//! `SilverStripe\Security\RememberLoginHash` – a "keep me signed in" token of a member on a device:
//! its table, generate(), clear(), the removal of a device's hash and the extension hooks.

use sea_query::{Alias, Expr, ExprTrait, Query};

use crate::orm::data_object::DataObjectHooks;
use crate::orm::data_object_schema::{ClassSpec, IndexConfig, DATA_OBJECT};
use crate::orm::{db_now, DataStore};
use crate::security::random_generator::RandomGenerator;
use crate::security::Member;

/// PHP class name `SilverStripe\Security\RememberLoginHash`.
pub const CLASS: &str = "SilverStripe\\Security\\RememberLoginHash";

/// ORM schema of RememberLoginHash.
pub static SPEC: ClassSpec = ClassSpec {
    class: CLASS,
    parent: DATA_OBJECT,
    table_name: Some("RememberLoginHash"),
    db: &[("DeviceID", "Varchar(40)"), ("Hash", "Varchar(160)"), ("ExpiryDate", "Datetime")],
    // `LoginSession` comes from session-manager's RememberLoginHashExtension, whose config is merged
    // before the class's own (the framework crate cannot name the session-manager class)
    has_one: &[("LoginSession", "SilverStripe\\SessionManager\\Models\\LoginSession"), ("Member", super::MEMBER_CLASS)],
    has_many: &[],
    defaults: &[],
    extensions: &[],
    cascade_deletes: &[],
    many_many: &[],
    belongs_many_many: &[],
    many_many_through: &[],
};

/// RememberLoginHash.token_expiry_days / device_expiry_days
pub fn token_expiry_days() -> i64 {
    crate::core::config::config::Config::for_class("SilverStripe\\Security\\RememberLoginHash").get_int("token_expiry_days").unwrap_or(0)
}
/// `RememberLoginHash.device_expiry_days` (0 when unset).
pub fn device_expiry_days() -> i64 {
    crate::core::config::config::Config::for_class("SilverStripe\\Security\\RememberLoginHash").get_int("device_expiry_days").unwrap_or(0)
}

/// A RememberLoginHash record; its ORM side is the DataObjectHooks implementation (`SINGLETON`)
pub struct RememberLoginHash {
    /// Record ID.
    pub id: i64,
    /// `DeviceID` field.
    pub device_id: String,
    /// `LoginSessionID` field.
    pub login_session_id: i64,
    /// the plain token (only known right after generate())
    pub token: String,
}

/// singleton(RememberLoginHash): the DataObjectHooks instance registered with the ORM
pub static SINGLETON: RememberLoginHash = RememberLoginHash { id: 0, device_id: String::new(), login_session_id: 0, token: String::new() };

impl DataObjectHooks for RememberLoginHash {
    fn indexes(&self) -> &'static [(&'static str, IndexConfig)] {
        &[("DeviceID", IndexConfig::True), ("Hash", IndexConfig::True)]
    }
}

/// `Extension<RememberLoginHash>` hooks (RememberLoginHash.extensions)
pub trait RememberLoginHashExtension: Sync {
    /// onAfterGenerateToken(): after RememberLoginHash::generate()
    fn on_after_generate_token(&self, _hash: &RememberLoginHash) {}
    /// onAfterRenewSession(): after CookieAuthenticationHandler logged the member in from the cookies
    fn on_after_renew_session(&self, _hash: &RememberLoginHash, _session: &mut crate::control::session::Session) {}
}

static EXTENSIONS: std::sync::RwLock<Vec<&'static dyn RememberLoginHashExtension>> = std::sync::RwLock::new(Vec::new());

/// RememberLoginHash::add_extension()
pub fn add_extension(e: &'static dyn RememberLoginHashExtension) {
    EXTENSIONS.write().unwrap().push(e);
}

/// `$this->extend('onAfterGenerateToken')`
pub fn extend_on_after_generate_token(hash: &RememberLoginHash) {
    for e in EXTENSIONS.read().unwrap().iter() {
        e.on_after_generate_token(hash);
    }
}

/// `$this->extend('onAfterRenewSession')`
pub fn extend_on_after_renew_session(hash: &RememberLoginHash, session: &mut crate::control::session::Session) {
    for e in EXTENSIONS.read().unwrap().iter() {
        e.on_after_renew_session(hash, session);
    }
}

fn sql<T: sea_query::QueryStatementWriter>(q: &T) -> String {
    q.to_string(sea_query::MysqlQueryBuilder)
}

impl RememberLoginHash {
    /// `RememberLoginHash::get()->filter('DeviceID', $device)->removeAll()`
    pub fn remove_device(store: &DataStore, device: &str) {
        store.exec(sql(&Query::delete().from_table(Alias::new("RememberLoginHash")).and_where(Expr::col(Alias::new("DeviceID")).eq(device)).to_owned()));
    }

    /// clear($member, $alcDevice) with logout_across_devices = false: the hash of this device
    pub fn clear(store: &DataStore, member_id: i64, device: Option<&str>) {
        if let Some(d) = device.filter(|d| !d.is_empty()) {
            store.exec(sql(&Query::delete()
                .from_table(Alias::new("RememberLoginHash"))
                .and_where(Expr::col(Alias::new("MemberID")).eq(member_id))
                .and_where(Expr::col(Alias::new("DeviceID")).eq(d))
                .to_owned()));
        }
    }

    /// generate($member): a new device ID and token; the token is stored hashed with the member's settings
    pub fn generate(store: &DataStore, member: &Member) -> Option<RememberLoginHash> {
        let device_id = loop {
            let d = RandomGenerator::random_token_sha1();
            let taken = store.rows(&Query::select().column(Alias::new("ID")).from(Alias::new("RememberLoginHash")).and_where(Expr::col(Alias::new("DeviceID")).eq(d.clone())).to_owned());
            if taken.is_empty() {
                break d;
            }
        };
        let token = RandomGenerator::random_token_sha1();
        let hash = member.encrypt_with_user_settings(&token)?;
        let now = db_now();
        let expiry = (chrono::Utc::now() + chrono::Duration::days(token_expiry_days())).format("%Y-%m-%d %H:%M:%S").to_string();
        let id = store.exec(sql(&Query::insert()
            .into_table(Alias::new("RememberLoginHash"))
            .columns(["ClassName", "LastEdited", "Created", "DeviceID", "Hash", "ExpiryDate", "MemberID"].map(Alias::new))
            .values_panic([CLASS.into(), now.clone().into(), now.into(), device_id.clone().into(), hash.into(), expiry.into(), member.id.into()])
            .to_owned()))?;
        let hash = RememberLoginHash { id: id as i64, device_id, login_session_id: 0, token };
        extend_on_after_generate_token(&hash);
        Some(hash)
    }

    /// `$rememberLoginHash->LoginSessionID = $id; $rememberLoginHash->write()`
    pub fn link_login_session(store: &DataStore, hash_id: i64, login_session_id: i64) {
        store.exec(sql(&Query::update()
            .table(Alias::new("RememberLoginHash"))
            .value(Alias::new("LoginSessionID"), login_session_id)
            .value(Alias::new("LastEdited"), db_now())
            .and_where(Expr::col(Alias::new("ID")).eq(hash_id))
            .to_owned()));
    }
}
