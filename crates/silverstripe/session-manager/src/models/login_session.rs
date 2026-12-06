//! `SilverStripe\SessionManager\Models\LoginSession`: a login session of a member on a device. Deleting it
//! terminates that session.

use sea_query::{Alias, Expr, ExprTrait, Query};

use framework::control::request::HttpRequest;
use framework::control::session::Session;
use framework::orm::data_object::DataObjectHooks;
use framework::orm::data_object_schema::{ClassSpec, IndexConfig, DATA_OBJECT};
use framework::orm::{db_now, get_i64, get_str, DataStore};
use framework::security::Member;
use framework::view::i18n::Translator;
use phpuseragentparser::UserAgentParser;

use crate::security::log_in_authentication_handler::LogInAuthenticationHandler;

/// The PHP class name of LoginSession.
pub const CLASS: &str = "SilverStripe\\SessionManager\\Models\\LoginSession";
/// The table of LoginSession.
pub const TABLE: &str = "LoginSession";

/// LoginSession DataObject config (the write side).
pub static SPEC: ClassSpec = ClassSpec {
    class: CLASS,
    parent: DATA_OBJECT,
    table_name: Some(TABLE),
    db: &[("LastAccessed", "DBDatetime"), ("IPAddress", "Varchar(45)"), ("UserAgent", "Text"), ("Persistent", "Boolean")],
    has_one: &[("Member", framework::security::member::CLASS)],
    has_many: &[],
    defaults: &[],
    extensions: &[],
    cascade_deletes: &[],
    many_many: &[],
    belongs_many_many: &[],
    many_many_through: &[],
};

/// The instance the ORM registry holds for the class config (default_sort, indexes)
pub static HOOKS: LoginSession = LoginSession {
    id: 0,
    created: String::new(),
    last_accessed: String::new(),
    ip_address: None,
    user_agent: None,
    persistent: false,
    member_id: 0,
};

impl DataObjectHooks for LoginSession {
    fn default_sort_config(&self) -> Option<&'static str> {
        Some("LastAccessed DESC")
    }

    fn indexes(&self) -> &'static [(&'static str, IndexConfig)] {
        &[("LastAccessed", IndexConfig::True)]
    }
}

/// LoginSession.default_session_lifetime
pub fn default_session_lifetime() -> i64 {
    framework::core::config::config::Config::for_class("SilverStripe\\SessionManager\\Models\\LoginSession").get_int("default_session_lifetime").unwrap_or(0)
}
/// LoginSession.anonymize_ip
pub const ANONYMIZE_IP: bool = false;
/// LoginSession.last_accessed_threshold
pub fn last_accessed_threshold() -> i64 {
    framework::core::config::config::Config::for_class("SilverStripe\\SessionManager\\Models\\LoginSession").get_int("last_accessed_threshold").unwrap_or(0)
}
/// Session.timeout (0: not set)
fn session_timeout() -> i64 {
    framework::core::config::config::Config::for_class("SilverStripe\\Control\\Session").get_int("timeout").unwrap_or(0)
}

/// A LoginSession record: one device a member is logged in on.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LoginSession {
    /// `ID`.
    pub id: i64,
    /// `Created`.
    pub created: String,
    /// `LastAccessed`.
    pub last_accessed: String,
    /// `IPAddress`.
    pub ip_address: Option<String>,
    /// `UserAgent`.
    pub user_agent: Option<String>,
    /// `Persistent`: whether the session was started with "remember me".
    pub persistent: bool,
    /// `MemberID`.
    pub member_id: i64,
}

thread_local! {
    /// the session variable of the request being handled (Controller::curr()->getRequest()->getSession())
    static REQUEST_LOGIN_SESSION_ID: std::cell::Cell<i64> = const { std::cell::Cell::new(0) };
}

/// Records the LoginSession ID of the request's session (set by the middleware and the handlers)
pub fn set_request_login_session_id(id: i64) {
    REQUEST_LOGIN_SESSION_ID.with(|c| c.set(id));
}

fn sql<T: sea_query::QueryStatementWriter>(q: &T) -> String {
    q.to_string(sea_query::MysqlQueryBuilder)
}

fn select() -> sea_query::SelectStatement {
    Query::select()
        .columns(["ID", "Created", "LastAccessed", "IPAddress", "UserAgent", "Persistent", "MemberID"].map(Alias::new))
        .from(Alias::new(TABLE))
        .to_owned()
}

impl LoginSession {
    fn from_rows(store: &DataStore, q: &sea_query::SelectStatement) -> Vec<LoginSession> {
        store
            .rows(q)
            .iter()
            .map(|r| LoginSession {
                id: get_i64(r, "ID"),
                created: get_str(r, "Created").unwrap_or_default(),
                last_accessed: get_str(r, "LastAccessed").unwrap_or_default(),
                ip_address: get_str(r, "IPAddress"),
                user_agent: get_str(r, "UserAgent"),
                persistent: get_i64(r, "Persistent") != 0,
                member_id: get_i64(r, "MemberID"),
            })
            .collect()
    }

    /// `LoginSession::get()->byID($id)`
    pub fn by_id(store: &DataStore, id: i64) -> Option<LoginSession> {
        if id <= 0 {
            return None;
        }
        Self::from_rows(store, &select().and_where(Expr::col(Alias::new("ID")).eq(id)).limit(1).to_owned()).pop()
    }

    /// canCreate(): only the system creates login sessions
    pub fn can_create(&self, _member: Option<&Member>) -> bool {
        false
    }

    /// canView(): members see their own sessions
    pub fn can_view(&self, member: Option<&Member>) -> bool {
        self.handle_permission(member)
    }

    /// canEdit(): nobody edits a login session
    pub fn can_edit(&self, _member: Option<&Member>) -> bool {
        false
    }

    /// canDelete(): members revoke their own sessions
    pub fn can_delete(&self, member: Option<&Member>) -> bool {
        self.handle_permission(member)
    }

    /// handlePermission(): must be logged in, and the session must be the member's own
    fn handle_permission(&self, member: Option<&Member>) -> bool {
        match member {
            None => false,
            Some(m) => self.member_id == m.id,
        }
    }

    /// LoginSession::find(): a persistent session of the member from the same IP and browser
    pub fn find(store: &DataStore, member: &Member, req: &HttpRequest) -> Option<LoginSession> {
        let mut q = select();
        q.and_where(Expr::col(Alias::new("IPAddress")).eq(Self::get_ip_from_request(Some(req))))
            .and_where(Expr::col(Alias::new("UserAgent")).eq(req.user_agent()))
            .and_where(Expr::col(Alias::new("MemberID")).eq(member.id))
            .and_where(Expr::col(Alias::new("Persistent")).eq(1))
            // default_sort
            .order_by(Alias::new("LastAccessed"), sea_query::Order::Desc)
            .limit(1);
        Self::from_rows(store, &q).pop()
    }

    /// LoginSession::generate()
    pub fn generate(store: &DataStore, member: &Member, persistent: bool, req: &HttpRequest) -> Option<LoginSession> {
        let now = db_now();
        let ip = Self::get_ip_from_request(Some(req));
        let id = store.exec(sql(&Query::insert()
            .into_table(Alias::new(TABLE))
            .columns(["ClassName", "LastEdited", "Created", "LastAccessed", "IPAddress", "UserAgent", "Persistent", "MemberID"].map(Alias::new))
            .values_panic([
                CLASS.into(),
                now.clone().into(),
                now.clone().into(),
                now.clone().into(),
                ip.clone().into(),
                req.user_agent().into(),
                (persistent as i64).into(),
                member.id.into(),
            ])
            .to_owned()))?;
        Some(LoginSession {
            id: id as i64,
            created: now.clone(),
            last_accessed: now,
            ip_address: ip,
            user_agent: Some(req.user_agent()),
            persistent,
            member_id: member.id,
        })
    }

    /// getFriendlyUserAgent(): "{browser} on {os}."
    pub fn get_friendly_user_agent(&self, t: &Translator) -> String {
        let Some(ua) = self.user_agent.as_deref().filter(|u| !u.is_empty() && *u != "0") else {
            return String::new();
        };
        let result = UserAgentParser.parse(ua);
        t.t(
            &format!("{CLASS}.BROWSER_ON_OS"),
            "{browser} on {os}.",
            &[("browser", result.browser().unwrap_or("").to_string()), ("os", result.platform().unwrap_or("").to_string())],
        )
    }

    /// LoginSession::getCurrentLoginSession(): the session of the request (LogInAuthenticationHandler's session variable)
    pub fn get_current_login_session(store: &DataStore, session: &Session) -> Option<LoginSession> {
        let id = session.get_int(&LogInAuthenticationHandler::get_session_variable()).unwrap_or(0);
        Self::by_id(store, id)
    }

    /// isCurrent(): this session is the one of the request
    pub fn is_current(&self, store: &DataStore, session: &Session) -> bool {
        Self::get_current_login_session(store, session).is_some_and(|c| c.id == self.id)
    }

    /// isCurrent() for the request being handled
    pub fn is_current_request(&self) -> bool {
        let id = REQUEST_LOGIN_SESSION_ID.with(|c| c.get());
        id != 0 && id == self.id
    }

    /// LoginSession::getCurrentSessions(): the member's persistent sessions and those accessed within the max age
    pub fn get_current_sessions(store: &DataStore, member: &Member) -> Vec<LoginSession> {
        let mut q = select();
        q.and_where(Expr::col(Alias::new("MemberID")).eq(member.id))
            .cond_where(
                sea_query::Cond::any()
                    .add(Expr::col(Alias::new("Persistent")).eq(1))
                    .add(Expr::col(Alias::new("LastAccessed")).gt(Self::get_max_age())),
            )
            .order_by(Alias::new("LastAccessed"), sea_query::Order::Desc);
        Self::from_rows(store, &q)
    }

    /// LoginSession::getMaxAge(): the oldest LastAccessed of a valid session
    pub fn get_max_age() -> String {
        let lifetime = Self::get_session_lifetime() + last_accessed_threshold();
        let now = chrono::NaiveDateTime::parse_from_str(&db_now(), "%Y-%m-%d %H:%M:%S").map(|t| t.and_utc().timestamp()).unwrap_or(0);
        chrono::DateTime::from_timestamp(now - lifetime, 0).map(|t| t.format("%Y-%m-%d %H:%M:%S").to_string()).unwrap_or_default()
    }

    /// LoginSession::getSessionLifetime(): Session.timeout, else default_session_lifetime
    pub fn get_session_lifetime() -> i64 {
        if session_timeout() != 0 {
            return session_timeout();
        }
        default_session_lifetime()
    }

    /// updateLastAccessed(): LastAccessed and IPAddress; DataObject::write() only writes a changed record
    pub fn update_last_accessed(&mut self, store: &DataStore, req: Option<&HttpRequest>) {
        let now = db_now();
        let ip = Self::get_ip_from_request(req);
        if self.last_accessed == now && self.ip_address == ip {
            return;
        }
        store.exec(sql(&Query::update()
            .table(Alias::new(TABLE))
            .value(Alias::new("LastAccessed"), now.clone())
            .value(Alias::new("IPAddress"), ip.clone())
            .value(Alias::new("LastEdited"), now.clone())
            .and_where(Expr::col(Alias::new("ID")).eq(self.id))
            .to_owned()));
        self.last_accessed = now;
        self.ip_address = ip;
    }

    /// DataObject::delete()
    pub fn delete(&self, store: &DataStore) {
        store.exec(sql(&Query::delete().from_table(Alias::new(TABLE)).and_where(Expr::col(Alias::new("ID")).eq(self.id)).to_owned()));
    }

    /// getIpFromRequest(): the request IP (IpUtils::anonymize() when anonymize_ip is set)
    fn get_ip_from_request(req: Option<&HttpRequest>) -> Option<String> {
        let ip = req?.ip.clone();
        if ANONYMIZE_IP {
            return Some(anonymize(&ip));
        }
        Some(ip)
    }
}

/// Symfony IpUtils::anonymize(): the last byte of IPv4, the last 80 bits of IPv6 set to zero
fn anonymize(ip: &str) -> String {
    match ip.parse::<std::net::IpAddr>() {
        Ok(std::net::IpAddr::V4(v4)) => {
            let o = v4.octets();
            std::net::Ipv4Addr::new(o[0], o[1], o[2], 0).to_string()
        }
        Ok(std::net::IpAddr::V6(v6)) => {
            let mut s = v6.segments();
            for x in s.iter_mut().skip(3) {
                *x = 0;
            }
            std::net::Ipv6Addr::from(s).to_string()
        }
        Err(_) => ip.to_string(),
    }
}
