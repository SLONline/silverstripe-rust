//! SilverStripe\Security\LoginAttempt – the record of a log in attempt: its table, the hashed e-mail
//! (setEmail()) and the record MemberAuthenticator::recordLoginAttempt() writes.

use sea_query::{Alias, Query};

use crate::orm::data_object::DataObjectHooks;
use crate::orm::{db_now, DataStore};
use crate::orm::data_object_schema::{ClassSpec, IndexConfig, DATA_OBJECT};

/// PHP class name `SilverStripe\Security\LoginAttempt`.
pub const CLASS: &str = "SilverStripe\\Security\\LoginAttempt";

/// ORM schema of LoginAttempt.
pub static SPEC: ClassSpec = ClassSpec {
    class: CLASS,
    parent: DATA_OBJECT,
    table_name: Some("LoginAttempt"),
    db: &[("EmailHashed", "Varchar(255)"), ("Status", "Enum('Success,Failure')"), ("IP", "Varchar(255)")],
    has_one: &[("Member", super::MEMBER_CLASS)],
    has_many: &[],
    defaults: &[],
    extensions: &[],
    cascade_deletes: &[],
    many_many: &[],
    belongs_many_many: &[],
    many_many_through: &[],
};

/// `LoginAttempt`: the DataObjectHooks of a login attempt record.
pub struct LoginAttempt;

impl LoginAttempt {
    /// setEmail(): the e-mail is stored as its sha1 hash (EmailHashed)
    pub fn hash_email(email: &str) -> String {
        super::sha1_hex(email)
    }

    /// MemberAuthenticator::recordLoginAttempt(): a LoginAttempt with the hashed e-mail, the status,
    /// the IP and the member
    pub fn record(store: &DataStore, email: &str, status: &str, ip: &str, member_id: i64) {
        let now = db_now();
        let q = Query::insert()
            .into_table(Alias::new("LoginAttempt"))
            .columns(["ClassName", "LastEdited", "Created", "EmailHashed", "Status", "IP", "MemberID"].map(Alias::new))
            .values_panic([
                CLASS.into(),
                now.clone().into(),
                now.into(),
                Self::hash_email(email).into(),
                status.into(),
                ip.to_string().into(),
                member_id.into(),
            ])
            .to_string(sea_query::MysqlQueryBuilder);
        store.exec(q);
    }
}

impl DataObjectHooks for LoginAttempt {
    fn indexes(&self) -> &'static [(&'static str, IndexConfig)] {
        &[("EmailHashed", IndexConfig::True)]
    }
}
