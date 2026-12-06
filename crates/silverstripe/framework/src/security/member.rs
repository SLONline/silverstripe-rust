//! SilverStripe\Security\Member – the ORM side (config, validate, onBeforeWrite, onAfterWrite,
//! onAfterDelete, encryptPassword, saveRequiresPasswordChangeOnNextLogin).
//!
//! The record side (the logged-in user, its permissions, Groups and log in state) and the ORM side are
//! one struct. `Member.belongs_many_many Groups` has no ORM relation: removeAll() of onAfterDelete() is a
//! delete of the `Group_Members` rows.

use crate::forms::validation::{ValidationResult, TYPE_ERROR};
use crate::orm::data_list::DataList;
use crate::orm::data_object::{DataObject, DataObjectHooks, OrmError, CHANGE_STRICT};
use crate::orm::data_object_schema::{ClassSpec, DATA_OBJECT};
use crate::orm::{db_now, DataStore};
use crate::php_serialize::PhpValue;
use crate::security::member_password::{self, MemberPassword};
use crate::control::session::random_hex;
use crate::security::password;
use sea_query::{Alias, Expr, ExprTrait, Query};
use crate::orm::{get_i64, get_str};
use crate::security::validation::entropy_password_validator::EntropyPasswordValidator;
use std::rc::Rc;
use super::permission_checkbox_set_field::{group_record_codes, PermissionCheckboxSetField};
use super::permission_checkbox_set_field_readonly::PermissionCheckboxSetFieldReadonly;
use crate::forms::checkbox_field::CheckboxField;
use crate::forms::confirmed_password_field::ConfirmedPasswordField;
use crate::forms::dropdown_field::DropdownField;
use crate::forms::field_list::FieldList;
use crate::forms::form_field::{rc, FieldRc, FormFieldTrait};
use crate::forms::listbox_field::ListboxField;
use crate::forms::numeric_field::NumericField;
use crate::forms::tab::Tab;
use crate::forms::tab_set::TabSet;
use crate::forms::text_field::TextField;
use crate::php_serialize::Key;
use crate::view::intl_locales;
use crate::view::Engine;

/// PHP class name `SilverStripe\Security\Member`.
pub const CLASS: &str = super::MEMBER_CLASS;

/// ORM schema of Member.
pub static SPEC: ClassSpec = ClassSpec {
    class: CLASS,
    parent: DATA_OBJECT,
    table_name: Some("Member"),
    db: &[
        ("FirstName", "Varchar"),
        ("Surname", "Varchar"),
        ("Email", "Varchar(254)"),
        ("TempIDHash", "Varchar(160)"),
        ("TempIDExpired", "Datetime"),
        ("Password", "Varchar(160)"),
        ("AutoLoginHash", "Varchar(160)"),
        ("AutoLoginExpired", "Datetime"),
        ("AutoLoginTempHash", "Varchar(64)"),
        ("PasswordEncryption", "Varchar(50)"),
        ("Salt", "Varchar(50)"),
        ("PasswordExpiry", "Date"),
        ("LockedOutUntil", "Datetime"),
        ("Locale", "Varchar(6)"),
        ("FailedLoginCount", "Int"),
    ],
    has_one: &[],
    has_many: &[("LoggedPasswords", member_password::CLASS), ("RememberLoginHashes", super::remember_login_hash::CLASS)],
    defaults: &[],
    // InheritedPermissionFlusher (framework _config/extensions.yml: onFlushCache); MemberReportExtension has no
    // write hooks; session-manager's MemberExtension adds has_many LoginSessions
    extensions: &[super::inherited_permission_flusher::CLASS, "SilverStripe\\SessionManager\\Extensions\\MemberExtension"],
    cascade_deletes: &[],
    many_many: &[],
    belongs_many_many: &[("Groups", "SilverStripe\\Security\\Group")],
    many_many_through: &[],
};

/// Member.unique_identifier_field
pub fn unique_identifier_field() -> String {
    crate::core::config::config::Config::for_class("SilverStripe\\Security\\Member").get_string("unique_identifier_field").unwrap_or_default()
}
/// Security.password_encryption_algorithm
pub fn password_encryption_algorithm() -> String {
    crate::core::config::config::Config::for_class("SilverStripe\\Security\\Security").get_string("password_encryption_algorithm").unwrap_or_default()
}
/// i18n.default_locale
const DEFAULT_LOCALE: &str = "en_US";

/// Member.lock_out_after_incorrect_logins / lock_out_delay_mins
pub(crate) const LOCK_OUT_AFTER: i64 = 10;
pub(crate) const LOCK_OUT_DELAY_MINS: i64 = 15;

/// A Member record (the logged-in user: its permissions, password and log in state). Its ORM side
/// is the DataObjectHooks implementation (registered with `SINGLETON`).
#[derive(Clone, Debug, Default)]
pub struct Member {
    /// Record ID.
    pub id: i64,
    /// `FirstName` field.
    pub first_name: Option<String>,
    /// `Surname` field.
    pub surname: Option<String>,
    /// `Email` field.
    pub email: Option<String>,
    /// `Password` field (the hash).
    pub password: Option<String>,
    /// `LockedOutUntil` field.
    pub locked_out_until: Option<String>,
    /// `FailedLoginCount` field.
    pub failed_login_count: i64,
    /// `Salt` field.
    pub salt: Option<String>,
    /// `PasswordEncryption` field (the encryptor name).
    pub password_encryption: Option<String>,
    /// `PasswordExpiry` field.
    pub password_expiry: Option<String>,
    /// direct groups and their ancestors (Member_GroupSet)
    pub group_ids: Vec<i64>,
    /// granted permission codes (groups + roles)
    pub codes: Vec<String>,
    /// Locale (read by load() for the CMS edit form)
    pub locale: Option<String>,
    /// `$member->DirectGroups()` (Group_Members; read by load())
    pub direct_group_ids: Vec<i64>,
}

impl Member {
    /// Member::generateRandomPassword(): 128 characters (EntropyPasswordValidator) of the four character sets in turn,
    /// in a random order
    pub fn generate_random_password() -> String {
        let charsets: [&[u8]; 4] = [b"abcdefghijklmnopqrstuvwyxz", b"ABCDEFGHIJKLMNOPQRSTUVWYXZ", b"0123456789", b"!@#$%^&*()_+-=[]{};:,./<>?"];
        let len = 128;
        let rnd = random_hex(len * 4);
        let bytes: Vec<u16> = (0..rnd.len()).step_by(4).map(|i| u16::from_str_radix(&rnd[i..i + 4], 16).unwrap_or(0)).collect();
        let mut chars: Vec<(u16, u8)> = (0..len)
            .map(|i| {
                let set = charsets[i % 4];
                (bytes[len + i], set[(bytes[i] as usize) % set.len()])
            })
            .collect();
        // randomise the order of the characters
        chars.sort_by_key(|(k, _)| *k);
        chars.into_iter().map(|(_, c)| c as char).collect()
    }
}

/// Member.temp_id_lifetime (seconds)
pub const TEMP_ID_LIFETIME: i64 = 259200;

impl Member {
    fn query() -> sea_query::SelectStatement {
        Query::select()
            .columns(
                ["ID", "FirstName", "Surname", "Email", "Password", "LockedOutUntil", "FailedLoginCount", "Salt", "PasswordEncryption", "PasswordExpiry"]
                    .map(Alias::new),
            )
            .from(Alias::new("Member"))
            .limit(1)
            .to_owned()
    }

    fn load_query(store: &DataStore, q: sea_query::SelectStatement) -> Option<Member> {
        let rows = store.rows(&q);
        let r = rows.first()?;
        let mut m = Member {
            id: get_i64(r, "ID"),
            first_name: get_str(r, "FirstName"),
            surname: get_str(r, "Surname"),
            email: get_str(r, "Email"),
            password: get_str(r, "Password"),
            locked_out_until: get_str(r, "LockedOutUntil"),
            failed_login_count: get_i64(r, "FailedLoginCount"),
            salt: get_str(r, "Salt"),
            password_encryption: get_str(r, "PasswordEncryption"),
            password_expiry: get_str(r, "PasswordExpiry"),
            group_ids: vec![],
            codes: vec![],
            locale: None,
            direct_group_ids: vec![],
        };
        m.load_permissions(store);
        Some(m)
    }

    /// `Member::get()->byID($id)`: None for a non-positive or unknown ID.
    pub fn by_id(store: &DataStore, id: i64) -> Option<Member> {
        if id <= 0 {
            return None;
        }
        Self::load_query(store, Self::query().and_where(Expr::col(Alias::new("ID")).eq(id)).to_owned())
    }

    /// `Member::get()->filter('Email', $email)->first()` (case-insensitive collation)
    pub fn by_email(store: &DataStore, email: &str) -> Option<Member> {
        Self::load_query(store, Self::query().and_where(Expr::col(Alias::new("Email")).eq(email)).to_owned())
    }

    /// Member::member_from_tempid(): the member with the TempIDHash, unless it has expired (temp_id_lifetime)
    pub fn member_from_tempid(store: &DataStore, tempid: &str) -> Option<Member> {
        let q = Self::query()
            .and_where(Expr::col(Alias::new("TempIDHash")).eq(tempid))
            .and_where(Expr::col(Alias::new("TempIDExpired")).gt(db_now()))
            .order_by(Alias::new("ID"), sea_query::Order::Asc)
            .to_owned();
        Self::load_query(store, q)
    }

    /// regenerateTempID(): a new random TempIDHash valid for temp_id_lifetime seconds
    pub fn regenerate_temp_id(&self, store: &DataStore) {
        let hash = super::random_generator::RandomGenerator::random_token_sha1();
        let now = chrono::NaiveDateTime::parse_from_str(&db_now(), "%Y-%m-%d %H:%M:%S").unwrap_or_default();
        let expired = (now + chrono::Duration::seconds(TEMP_ID_LIFETIME)).format("%Y-%m-%d %H:%M:%S").to_string();
        self.update(store, vec![("TempIDHash", hash.into()), ("TempIDExpired", expired.into())]);
    }

    /// afterMemberLoggedIn(): forgive the failed logins, clear the lock out and regenerate the TempID
    pub fn after_member_logged_in(&self, store: &DataStore) {
        self.register_successful_login(store);
        self.regenerate_temp_id(store);
    }

    /// Permission::groupList() / permissions_for_member() of the member (Permission::$cache_permissions)
    fn load_permissions(&mut self, store: &DataStore) {
        self.group_ids = super::permission::Permission::group_list(store, self.id).unwrap_or_default();
        self.codes = super::permission::Permission::permissions_for_member(store, self.id);
    }

    /// Permission::checkMember($member, $codes)
    pub fn has_permission(&self, codes: &[&str]) -> bool {
        self.check(codes)
    }

    /// Permission::checkMember($member, $codes): any of the codes, with the CMS_ACCESS special cases and
    /// ADMIN implying all (Permission.admin_implies_all)
    pub fn check(&self, codes: &[&str]) -> bool {
        super::permission::check_codes(&self.codes, codes, super::permission::admin_implies_all())
    }

    /// `Member::inGroups($groups)`: whether the member is in any of the group IDs (including inherited groups).
    pub fn in_groups(&self, ids: &[i64]) -> bool {
        self.group_ids.iter().any(|g| ids.contains(g))
    }

    /// Member::getName()
    pub fn name(&self) -> String {
        let f = self.first_name.clone().unwrap_or_default();
        let s = self.surname.clone().unwrap_or_default();
        if s.is_empty() { f } else { format!("{f} {s}").trim().to_string() }
    }

    /// Member::encryptWithUserSettings()
    pub fn encrypt_with_user_settings(&self, s: &str) -> Option<String> {
        Self::encrypt_with_settings(self.password_encryption.as_deref(), self.salt.as_deref(), s)
    }

    /// encryptWithUserSettings() of the given PasswordEncryption and Salt: without both the string as it is
    pub fn encrypt_with_settings(algorithm: Option<&str>, salt: Option<&str>, string: &str) -> Option<String> {
        if string.is_empty() {
            return None;
        }
        match (algorithm.filter(|a| !a.is_empty()), salt.filter(|s| !s.is_empty())) {
            (Some(a), Some(s)) => password::encrypt(a, string, s),
            _ => Some(string.to_string()),
        }
    }

    /// Member::isPasswordExpired()
    pub fn is_password_expired(&self) -> bool {
        // strtotime(date('Y-m-d')) >= strtotime($this->PasswordExpiry): a date is midnight, a datetime (the
        // unsaved value of saveRequiresPasswordChangeOnNextLogin()) keeps its time
        match self.password_expiry.as_deref().filter(|d| !d.is_empty()) {
            Some(d) if d.len() > 10 => format!("{} 00:00:00", &db_now()[..10]).as_str() >= d,
            Some(d) => &d[..d.len().min(10)] <= &db_now()[..10],
            None => false,
        }
    }

    pub(crate) fn update(&self, store: &DataStore, values: Vec<(&str, sea_query::Value)>) {
        let mut q = Query::update();
        q.table(Alias::new("Member"));
        for (k, v) in values {
            q.value(Alias::new(k), v);
        }
        q.value(Alias::new("LastEdited"), db_now());
        q.and_where(Expr::col(Alias::new("ID")).eq(self.id));
        store.exec(q.to_string(sea_query::MysqlQueryBuilder));
    }

    /// registerFailedLogin(): count the failure; lock out after lock_out_after_incorrect_logins
    pub(crate) fn register_failed_login(&self, store: &DataStore) {
        let mut count = self.failed_login_count + 1;
        let mut vals: Vec<(&str, sea_query::Value)> = vec![];
        if count >= LOCK_OUT_AFTER {
            let until = (chrono::Utc::now() + chrono::Duration::minutes(LOCK_OUT_DELAY_MINS)).format("%Y-%m-%d %H:%M:%S").to_string();
            vals.push(("LockedOutUntil", until.into()));
            count = 0;
        }
        vals.push(("FailedLoginCount", count.into()));
        self.update(store, vals);
    }

    /// registerSuccessfulLogin(): reset the failure count and the lock out
    pub(crate) fn register_successful_login(&self, store: &DataStore) {
        if self.failed_login_count != 0 || self.locked_out_until.is_some() {
            self.update(store, vec![("FailedLoginCount", 0.into()), ("LockedOutUntil", sea_query::Value::String(None))]);
        }
    }

    /// Member::isLockedOut()
    pub(crate) fn is_locked_out(&self, store: &DataStore) -> bool {
        if let Some(until) = &self.locked_out_until {
            if until.as_str() > db_now().as_str() {
                return true;
            }
        }
        let rows = store.rows(
            &Query::select()
                .columns([Alias::new("Status"), Alias::new("Created")])
                .from(Alias::new("LoginAttempt"))
                .and_where(Expr::col(Alias::new("EmailHashed")).eq(super::login_attempt::LoginAttempt::hash_email(self.email.as_deref().unwrap_or(""))))
                .order_by(Alias::new("Created"), sea_query::Order::Desc)
                .limit(LOCK_OUT_AFTER as u64)
                .to_owned(),
        );
        if (rows.len() as i64) < LOCK_OUT_AFTER || rows.iter().any(|r| get_str(r, "Status").as_deref() == Some("Success")) {
            return false;
        }
        let first = rows.first().and_then(|r| get_str(r, "Created")).unwrap_or_default();
        let Ok(t) = chrono::NaiveDateTime::parse_from_str(&first, "%Y-%m-%d %H:%M:%S") else { return false };
        chrono::Utc::now().timestamp() < t.and_utc().timestamp() + LOCK_OUT_DELAY_MINS * 60
    }
}


/// singleton(Member): the DataObjectHooks instance registered with the ORM
pub static SINGLETON: Member = Member {
    id: 0,
    first_name: None,
    surname: None,
    email: None,
    password: None,
    locked_out_until: None,
    failed_login_count: 0,
    salt: None,
    password_encryption: None,
    password_expiry: None,
    group_ids: Vec::new(),
    codes: Vec::new(),
    locale: None,
    direct_group_ids: Vec::new(),
};

impl Member {
    /// Member::encryptPassword()
    fn encrypt_password(obj: &mut DataObject) {
        // reset salt so that it gets regenerated
        obj.set_field("Salt", PhpValue::str(""));
        // Security::encrypt_password() with the default algorithm (the PasswordEncryption is not changed by the form)
        let algorithm = if obj.is_changed(Some("PasswordEncryption"), CHANGE_STRICT) {
            obj.get_str("PasswordEncryption")
        } else {
            password_encryption_algorithm().to_string()
        };
        let pw = obj.get_str("Password");
        let (hash, salt) = match algorithm.as_str() {
            "blowfish" => {
                let salt = password::blowfish_salt();
                (password::blowfish(&pw, &salt).unwrap_or_default(), salt)
            }
            a => (password::encrypt(a, &pw, "").unwrap_or_default(), String::new()),
        };
        obj.set_field("Password", PhpValue::Str(hash));
        obj.set_field("Salt", PhpValue::Str(salt));
        obj.set_field("PasswordEncryption", PhpValue::Str(algorithm));
        // If we haven't manually set a password expiry (Member.password_expiry_days is not set)
        if !obj.is_changed(Some("PasswordExpiry"), CHANGE_STRICT) {
            obj.set_field("PasswordExpiry", PhpValue::Null);
        }
    }

    /// Member::canEdit() of the record for the current user
    fn can_edit_object(ds: &DataStore, obj: &DataObject) -> bool {
        let Some(m) = ds.viewer.as_deref() else { return false };
        if obj.id() == m.id || m.has_permission(&["ADMIN"]) {
            return true;
        }
        if !m.check(&["CMS_ACCESS_SecurityAdmin"]) {
            return false;
        }
        !super::Member::by_id(ds, obj.id()).is_some_and(|r| r.has_permission(&["ADMIN"]))
    }

    /// Member::saveRequiresPasswordChangeOnNextLogin(): an expiry of now for a checked box (only future expiries
    /// change), none for an unchecked box of an expired password
    fn save_requires_password_change_on_next_login(ds: &DataStore, obj: &mut DataObject, value: &PhpValue) {
        if !Self::can_edit_object(ds, obj) {
            return;
        }
        let current = obj.get_field("PasswordExpiry");
        let current_str = current.to_php_string();
        let today = &db_now()[..10];
        let in_future = !current_str.is_empty() && current_str.as_str() > db_now().as_str();
        if value.truthy() && (!current.truthy() || in_future) {
            obj.set_field("PasswordExpiry", PhpValue::Str(db_now()));
        } else if !value.truthy() && !current_str.is_empty() && &current_str[..current_str.len().min(10)] <= today {
            obj.set_field("PasswordExpiry", PhpValue::Null);
        }
    }
}

impl DataObjectHooks for Member {
    /// Member::getLocale(); Member::getTitle() (no title_format config): "Surname, FirstName", either of them, null; for
    /// ID 0 the Surname
    fn getter(&self, _ds: &DataStore, obj: &DataObject, name: &str) -> Option<PhpValue> {
        // Member::getLocale(): the Locale field, else the default_locale config
        if name == "locale" {
            let locale = obj.get_field("Locale");
            return Some(if locale.truthy() { locale } else { PhpValue::Str(crate::i18n::i18n::I18n::default_locale()) });
        }
        if name != "title" {
            return None;
        }
        if matches!(obj.get_field("ID"), PhpValue::Int(0)) {
            return Some(obj.get_field("Surname"));
        }
        let (surname, first) = (obj.get_field("Surname"), obj.get_field("FirstName"));
        Some(match (surname.truthy(), first.truthy()) {
            (true, true) => PhpValue::Str(format!("{}, {}", surname.to_php_string(), first.to_php_string())),
            (true, false) => surname,
            (false, true) => first,
            (false, false) => PhpValue::Null,
        })
    }

    /// Member::requireDefaultRecords(): the default admin (the default groups were built by
    /// Group::requireDefaultRecords() already)
    fn require_default_records(&self, ds: &DataStore, _class: &str) -> Result<(), OrmError> {
        crate::security::default_admin_service::DefaultAdminService::find_or_create_default_admin(ds)?;
        Ok(())
    }

    fn default_sort_config(&self) -> Option<&'static str> {
        Some("\"Surname\", \"FirstName\"")
    }

    fn indexes(&self) -> &'static [(&'static str, crate::orm::data_object_schema::IndexConfig)] {
        use crate::orm::data_object_schema::IndexConfig;
        &[
            ("Email", IndexConfig::True),
            // Needed for getting records by token
            ("AutoLoginHash", IndexConfig::True),
            ("AutoLoginTempHash", IndexConfig::True),
            ("TempIDHash", IndexConfig::True),
        ]
    }

    fn set_property(&self, ds: &DataStore, obj: &mut DataObject, name: &str, value: &PhpValue) -> bool {
        // Form::saveInto(): `save{$name}()`
        if name == "RequiresPasswordChangeOnNextLogin" {
            Member::save_requires_password_change_on_next_login(ds, obj, value);
            return true;
        }
        // __set('Name'): setName()
        if name == "Name" {
            set_name(obj, &value.to_php_string());
            return true;
        }
        false
    }

    /// Member::validate(): the password validator for a new member with a password or a changed password
    fn validate(&self, ds: &DataStore, obj: &DataObject, result: &mut ValidationResult) {
        if (!obj.is_in_db() && obj.get_field("Password").truthy()) || obj.is_changed(Some("Password"), CHANGE_STRICT) {
            let pw = obj.get_str("Password");
            // Member.password_validator: EntropyPasswordValidator (none after set_password_validator(null))
            if !password_validator_enabled() {
                return;
            }
            result.combine_and(&EntropyPasswordValidator::validate(ds, &pw, obj.id()));
        }
    }

    /// Member::onBeforeWrite()
    fn on_before_write(&self, ds: &DataStore, obj: &mut DataObject) -> Result<(), OrmError> {
        // Remove any line-break or space characters accidentally added during a copy-paste operation
        if obj.get_field("Email").truthy() {
            let email = obj.get_str("Email").trim().to_string();
            obj.set_field("Email", PhpValue::Str(email));
        }
        // If a member with the same "unique identifier" already exists with a different ID, don't allow merging.
        let identifier = obj.get_field(&unique_identifier_field());
        if identifier.truthy() {
            let mut list = DataList::create(CLASS).set_use_cache(true).filter(&unique_identifier_field(), identifier.clone());
            if obj.id() != 0 {
                list = list.exclude("ID", PhpValue::Int(obj.id()));
            }
            if let Some(existing) = list.first(ds)? {
                let mut result = ValidationResult::new();
                result.add_error(
                    &format!(
                        "Can't overwrite existing member #{} with identical identifier ({} = {}))",
                        existing.id(),
                        &unique_identifier_field(),
                        identifier.to_php_string()
                    ),
                    TYPE_ERROR,
                );
                return Err(OrmError::validation_plain(result));
            }
        }
        // The test on $this->ID is used for when records are initially created
        if obj.id() == 0 || obj.is_changed(Some("Password"), CHANGE_STRICT) {
            Member::encrypt_password(obj);
        }
        if !obj.get_field("PasswordEncryption").truthy() {
            obj.set_field("PasswordEncryption", PhpValue::str(password_encryption_algorithm()));
        }
        // save locale
        if !obj.get_field("Locale").truthy() {
            obj.set_field("Locale", PhpValue::str(DEFAULT_LOCALE));
        }
        // Ensure FailedLoginCount is non-negative
        if obj.get_field("FailedLoginCount").to_int() < 0 {
            obj.set_field("FailedLoginCount", PhpValue::Int(0));
        }
        Ok(())
    }

    /// Member::onAfterWrite(): MemberPassword::log() of a changed password (password_logging_enabled)
    fn on_after_write(&self, ds: &DataStore, obj: &mut DataObject) -> Result<(), OrmError> {
        if obj.is_changed(Some("Password"), CHANGE_STRICT) {
            MemberPassword::log(ds, obj)?;
        }
        Ok(())
    }

    /// Member::onAfterDelete(): deletePasswordLogs(), `$this->Groups()->removeAll()`
    fn on_after_delete(&self, ds: &DataStore, obj: &mut DataObject) -> Result<(), OrmError> {
        let id = obj.get_field("ID").to_int();
        for mut p in DataList::create(member_password::CLASS).filter("MemberID", PhpValue::Int(id)).to_vec(ds)? {
            p.delete(ds)?;
        }
        ds.prepared_exec("DELETE FROM \"Group_Members\" WHERE (\"Group_Members\".\"MemberID\" = ?)", &[PhpValue::Int(id)])?;
        Ok(())
    }

    fn default_sort(&self) -> Option<&'static str> {
        Some("Surname")
    }
}

// ---------------------------------------------------------------- getCMSFields() and the edit form record API


/// `Extension<Member>` (Member.extensions) hooks a module adds
pub trait MemberExtension: Sync {
    /// updateCMSFields()
    fn update_cms_fields(&self, _member: &Member, _fields: &FieldList, _e: &Engine, _ds: &DataStore, _current: Option<&Member>) {}
}

static EXTENSIONS: std::sync::RwLock<Vec<&'static dyn MemberExtension>> = std::sync::RwLock::new(Vec::new());

thread_local! {
    /// Member::$password_validator set to null (SapphireTest::setUp())
    static NO_PASSWORD_VALIDATOR: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Member::set_password_validator($validator): false is `null` (no validation of passwords), true the
/// configured EntropyPasswordValidator
pub fn set_password_validator(enabled: bool) {
    NO_PASSWORD_VALIDATOR.with(|n| n.set(!enabled));
}

/// Member::password_validator() is set
pub fn password_validator_enabled() -> bool {
    !NO_PASSWORD_VALIDATOR.with(|n| n.get())
}

/// Member::add_extension()
pub fn add_extension(e: &'static dyn MemberExtension) {
    EXTENSIONS.write().unwrap().push(e);
}

impl Member {
    /// A new member (`item/new`)
    pub fn new_record() -> Member {
        // Member::populateDefaults(): i18n.default_locale
        Member { locale: Some("en_US".into()), ..Member::default() }
    }

    /// `DataList::byID($id)`
    pub fn load(ds: &DataStore, id: i64) -> Option<Member> {
        let member = Member::by_id(ds, id)?;
        let locale = ds
            .prepared("SELECT \"Locale\" FROM \"Member\" WHERE \"ID\" = ?", &[PhpValue::Int(id)])
            .ok()
            .and_then(|r| r.first().and_then(|r| r.first()).map(|(_, v)| v.clone()))
            .filter(|v| !v.is_null())
            .map(|v| v.to_php_string());
        let direct_group_ids = ds
            .prepared("SELECT \"GroupID\" FROM \"Group_Members\" WHERE \"MemberID\" = ? ORDER BY \"GroupID\"", &[PhpValue::Int(id)])
            .unwrap_or_default()
            .iter()
            .filter_map(|r| r.first().map(|(_, v)| v.to_int()))
            .collect();
        Some(Member { locale, direct_group_ids, ..member })
    }

    /// The record ID.
    pub fn id(&self) -> i64 {
        self.id
    }

    /// Member::getTitle()
    pub fn title(&self) -> Option<String> {
        let first = self.first_name.clone().filter(|s| !s.is_empty());
        let surname = self.surname.clone().filter(|s| !s.is_empty());
        match (surname, first) {
            (Some(s), Some(f)) => Some(format!("{s}, {f}")),
            (Some(s), None) => Some(s),
            (None, Some(f)) => Some(f),
            (None, None) => None,
        }
    }

    /// Member::canView()
    pub fn can_view(&self, member: Option<&Member>) -> bool {
        let Some(m) = member else { return false };
        // members can usually view their own record
        if self.id() == m.id {
            return true;
        }
        m.check(&["CMS_ACCESS_SecurityAdmin"])
    }

    /// Member::canEdit()
    pub fn can_edit(&self, member: Option<&Member>) -> bool {
        let Some(m) = member else { return false };
        if self.id() == m.id {
            return true;
        }
        if m.has_permission(&["ADMIN"]) {
            return true;
        }
        if !m.check(&["CMS_ACCESS_SecurityAdmin"]) {
            return false;
        }
        // Don't not allow for an non-Admin to edit an Admin
        !self.has_permission(&["ADMIN"])
    }

    /// Member::canDelete()
    pub fn can_delete(&self, member: Option<&Member>) -> bool {
        let Some(m) = member else { return false };
        // Members are not allowed to remove themselves
        if self.id() != 0 && m.id == self.id() {
            return false;
        }
        if m.has_permission(&["ADMIN"]) {
            return true;
        }
        if !m.check(&["CMS_ACCESS_SecurityAdmin"]) {
            return false;
        }
        !self.has_permission(&["ADMIN"])
    }

    /// DataObject::canCreate(): ADMIN
    pub fn can_create(&self, member: Option<&Member>) -> bool {
        member.is_some_and(|m| m.has_permission(&["ADMIN"]))
    }

    /// Member::getMemberPasswordField()
    fn member_password_field(&self, e: &Engine, current: Option<&Member>) -> FieldRc {
        let editing_password = self.id() != 0;
        let label = if editing_password {
            e.t(&format!("{CLASS}.EDIT_PASSWORD"), "New Password", &[])
        } else {
            e.t(&format!("{CLASS}.db_Password"), "Password", &[])
        };
        let mut password = ConfirmedPasswordField::new(&e.i18n, "Password", Some(&label), PhpValue::Null, editing_password, None);
        password.set_is_on_member_form(true);
        // If editing own password, require confirmation of existing
        if editing_password && current.is_some_and(|c| c.id == self.id()) {
            password.set_require_existing_password(true);
        }
        if !editing_password {
            password.set_can_be_empty(true);
            password.set_random_password_callback(true);
            password.set_require_strong_password(false);
        }
        rc(password)
    }

    /// Member::getCMSFields() with the record's values (Form::loadDataFrom())
    pub fn cms_fields(&self, e: &Engine, ds: &DataStore, current: Option<&Member>) -> FieldList {
        let m = self;
        let text = |name: &str, title: String, value: &Option<String>, max: i64| -> FieldRc {
            rc(TextField::new(name, Some(PhpValue::Str(title)), value.clone().map(PhpValue::Str).unwrap_or(PhpValue::Null), Some(max)))
        };
        let mut main: Vec<FieldRc> = vec![
            text("FirstName", e.t(&format!("{CLASS}.FIRSTNAME"), "First Name", &[]), &m.first_name, 255),
            text("Surname", e.t(&format!("{CLASS}.SURNAME"), "Surname", &[]), &m.surname, 255),
            text("Email", e.t(&format!("{CLASS}.EMAIL"), "Email", &[]), &m.email, 254),
            // Build change password field
            self.member_password_field(e, current),
        ];
        let locales: Vec<(Key, PhpValue)> =
            intl_locales::known_locales(&e.i18n.dirs).into_iter().map(|(k, v)| (Key::Str(k), PhpValue::Str(v))).collect();
        main.push(rc(DropdownField::new(
            "Locale",
            Some(PhpValue::Str(e.t(&format!("{CLASS}.INTERFACELANG"), "Interface Language", &[]))),
            PhpValue::Array(locales),
            self.locale.clone().map(PhpValue::Str).unwrap_or(PhpValue::Null),
        )));
        // Member.lock_out_after_incorrect_logins is set: FailedLoginCount stays
        main.push(rc(NumericField::new(
            "FailedLoginCount",
            Some(PhpValue::Str(e.t(&format!("{CLASS}.db_FailedLoginCount"), "Failed login count", &[]))),
            // loadDataFrom($record, MERGE_IGNORE_FALSEISH) of a new record: a 0 is not loaded
            if self.id() == 0 && m.failed_login_count == 0 { PhpValue::Null } else { PhpValue::Int(m.failed_login_count) },
            None,
        )));
        let fields = FieldList::new(vec![rc(TabSet::new(
            "Root",
            None,
            vec![rc(Tab::new("Main", Some(&e.t("SilverStripe\\Forms\\FormScaffolder.TABMAIN", "Main", &[])), main))],
        ))]);

        if current.is_some_and(|c| c.has_permission(&["EDIT_PERMISSIONS"])) {
            // Filter allowed groups (Member::disallowedGroups(): none for an admin)
            let mut groups_map: Vec<(i64, String)> = group_breadcrumbs(ds);
            groups_map.sort_by(|a, b| a.1.as_bytes().cmp(b.1.as_bytes()));
            let mut listbox = ListboxField::new(
                "DirectGroups",
                Some(PhpValue::Str(e.t("SilverStripe\\Security\\Group.PLURALNAME", "Groups", &[]))),
                PhpValue::Array(groups_map.iter().map(|(id, t)| (Key::Int(*id), PhpValue::Str(t.clone()))).collect()),
                PhpValue::Array(self.direct_group_ids.iter().enumerate().map(|(i, id)| (Key::Int(i as i64), PhpValue::Int(*id))).collect()),
                PhpValue::Null,
            );
            // Member::DirectGroups(): getManyManyComponents('Groups')
            listbox.relation_method = Some("Groups");
            listbox.base_mut().set_attribute("data-placeholder", PhpValue::Str(e.t(&format!("{CLASS}.ADDGROUP"), "Add group", &[])));
            let _ = fields.add_field_to_tab("Root.Main", rc(listbox), None);

            // Add permission field (readonly to avoid complicated group assignment logic).
            if self.id() != 0 {
                let ids: Vec<i64> = member_group_ids(ds, self.id());
                let records = Rc::new(group_record_codes(e, ds, &ids, "Permissions"));
                let current_is_admin = current.is_some_and(|c| c.has_permission(&["ADMIN"]));
                let field = PermissionCheckboxSetField::new(
                    e,
                    ds,
                    "Permissions",
                    Some(PhpValue::Bool(false)),
                    super::permission::CLASS,
                    "GroupID",
                    Some((records, ids.len())),
                    current_is_admin,
                );
                let mut field = field;
                // the field's form record is this member: an admin member's codes are shown as inherited
                field.record_is_admin_member = self.has_permission(&["ADMIN"]);
                let _ = fields.find_or_make_tab("Root.Permissions", Some(&e.t("SilverStripe\\Security\\Permission.PLURALNAME", "Permissions", &[])));
                let _ = fields.add_field_to_tab("Root.Permissions", rc(PermissionCheckboxSetFieldReadonly::new(field)), None);
            }
        }
        if let Some(tab) = fields.field_by_name("Root.Permissions") {
            tab.borrow_mut().base_mut().add_extra_class("readonly");
        }

        // We can allow an admin to require a user to change their password. But:
        // - Don't show a read only field if the user cannot edit this record
        // - Don't show if a user views their own profile (just let them reset their own password)
        if current.is_some_and(|c| c.id != self.id()) && self.can_edit(current) {
            let require = CheckboxField::new(
                "RequiresPasswordChangeOnNextLogin",
                Some(PhpValue::Str(e.t(&format!("{CLASS}.RequiresPasswordChangeOnNextLogin"), "Requires password change on next log in", &[]))),
                PhpValue::Bool(m.is_password_expired()),
            );
            fields.insert_after("Password", rc(require), false);
            if let Some(p) = fields.data_field_by_name("Password") {
                p.borrow_mut().base_mut().add_extra_class("form-field--no-divider mb-0 pb-0");
            }
        }

        // $this->extend('updateCMSFields', $fields)
        let extensions: Vec<&'static dyn MemberExtension> = EXTENSIONS.read().unwrap().clone();
        for ext in extensions {
            ext.update_cms_fields(self, &fields, e, ds, current);
        }
        fields
    }
}

/// `Group::get()` with getBreadcrumbs(' > ') of each group
fn group_breadcrumbs(ds: &DataStore) -> Vec<(i64, String)> {
    let rows = ds.prepared("SELECT \"ID\", \"Title\", \"ParentID\" FROM \"Group\" ORDER BY \"Sort\", \"ID\"", &[]).unwrap_or_default();
    let groups: Vec<(i64, String, i64)> = rows
        .iter()
        .map(|r| {
            let get = |i: usize| r.get(i).map(|(_, v)| v.clone()).unwrap_or(PhpValue::Null);
            (get(0).to_int(), get(1).to_php_string(), get(2).to_int())
        })
        .collect();
    groups
        .iter()
        .map(|(id, title, parent)| {
            let mut crumbs = vec![title.clone()];
            let mut p = *parent;
            let mut seen = vec![*id];
            while p != 0 && !seen.contains(&p) {
                seen.push(p);
                match groups.iter().find(|g| g.0 == p) {
                    Some(g) => {
                        crumbs.insert(0, g.1.clone());
                        p = g.2;
                    }
                    None => break,
                }
            }
            (*id, crumbs.join(" > "))
        })
        .collect()
}

/// `$member->getManyManyComponents('Groups')`
fn member_group_ids(ds: &DataStore, id: i64) -> Vec<i64> {
    ds.prepared(
        "SELECT \"Group\".\"ID\" FROM \"Group\" INNER JOIN \"Group_Members\" ON \"Group_Members\".\"GroupID\" = \"Group\".\"ID\" WHERE \"Group_Members\".\"MemberID\" = ? ORDER BY \"Group\".\"Sort\", \"Group\".\"ID\"",
        &[PhpValue::Int(id)],
    )
    .unwrap_or_default()
    .iter()
    .filter_map(|r| r.first().map(|(_, v)| v.to_int()))
    .collect()
}

impl crate::forms::grid_field::grid_field_detail_form_item_request::DetailRecord for Member {
    fn class_name(&self) -> &'static str {
        CLASS
    }
    /// the in-memory PasswordExpiry of saveRequiresPasswordChangeOnNextLogin() (a datetime)
    fn saved(&self, ds: &DataStore, obj: &crate::orm::data_object::DataObject) -> Option<Rc<dyn crate::forms::grid_field::grid_field_detail_form_item_request::DetailRecord>> {
        let mut record = Member::load(ds, obj.id())?;
        let expiry = obj.get_field("PasswordExpiry");
        record.password_expiry = if expiry.is_null() { None } else { Some(expiry.to_php_string()) };
        Some(Rc::new(record))
    }
    fn load_by_id(&self, ds: &DataStore, id: i64) -> Option<Rc<dyn crate::forms::grid_field::grid_field_detail_form_item_request::DetailRecord>> {
        Member::load(ds, id).map(|r| Rc::new(r) as Rc<dyn crate::forms::grid_field::grid_field_detail_form_item_request::DetailRecord>)
    }
    fn id(&self) -> i64 {
        Member::id(self)
    }
    fn title(&self) -> Option<String> {
        Member::title(self)
    }
    /// Member::getTitle() of an ID 0: the Surname
    fn deleted_title(&self) -> Option<String> {
        self.surname.clone()
    }
    fn can_view(&self, member: Option<&Member>) -> bool {
        Member::can_view(self, member)
    }
    fn can_edit(&self, member: Option<&Member>) -> bool {
        Member::can_edit(self, member)
    }
    fn can_delete(&self, member: Option<&Member>) -> bool {
        Member::can_delete(self, member)
    }
    fn can_create(&self, member: Option<&Member>) -> bool {
        Member::can_create(self, member)
    }
    fn cms_fields(&self, e: &Engine, ds: &DataStore, current: Option<&Member>) -> FieldList {
        Member::cms_fields(self, e, ds, current)
    }
    /// Member.require_sudo_mode
    fn require_sudo_mode(&self) -> bool {
        true
    }
    /// Member::getCMSCompositeValidator(): getValidator() (Member_Validator for this member); the record of the
    /// item request is this member
    fn cms_composite_validator(&self, ds: &DataStore) -> Box<dyn crate::forms::validation::validator::Validator> {
        let id = Member::id(self);
        Box::new(crate::forms::validation::composite_validator::CompositeValidator::new(vec![Box::new(
            super::member_validator::MemberValidator::new(ds, id, Some(id)),
        )]))
    }
    fn singular_name(&self, e: &Engine) -> String {
        e.translate(&format!("{CLASS}.SINGULARNAME"), "Member")
    }
}

/// Member::setName($name) / splitName($name): the last space-separated word is the Surname, the rest the
/// FirstName
pub fn set_name(obj: &mut DataObject, name: &str) {
    let mut parts: Vec<&str> = name.split(' ').collect();
    let surname = parts.pop().unwrap_or("").to_string();
    obj.set_field("Surname", PhpValue::Str(surname));
    obj.set_field("FirstName", PhpValue::Str(parts.join(" ")));
}

#[cfg(test)]
mod set_name_tests {
    use super::*;

    #[test]
    fn splits_like_php() {
        let mut m = DataObject::hydrated(CLASS, Default::default());
        set_name(&mut m, "Jürgen Peter Müller");
        assert_eq!(m.get_str("FirstName"), "Jürgen Peter");
        assert_eq!(m.get_str("Surname"), "Müller");
        set_name(&mut m, "admin");
        assert_eq!(m.get_str("FirstName"), "");
        assert_eq!(m.get_str("Surname"), "admin");
    }
}
