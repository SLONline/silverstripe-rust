//! SilverStripe\Security\MemberPassword – the password history of a member (log(), checkPassword()).

use crate::orm::data_list::DataList;
use crate::orm::data_object::{DataObject, DataObjectHooks, OrmError};
use crate::orm::data_object_schema::{ClassSpec, DATA_OBJECT};
use crate::orm::DataStore;
use crate::php_serialize::PhpValue;
use crate::security::password;

/// PHP class name `SilverStripe\Security\MemberPassword`.
pub const CLASS: &str = "SilverStripe\\Security\\MemberPassword";

/// ORM schema of MemberPassword.
pub static SPEC: ClassSpec = ClassSpec {
    class: CLASS,
    parent: DATA_OBJECT,
    table_name: Some("MemberPassword"),
    db: &[("Password", "Varchar(160)"), ("Salt", "Varchar(50)"), ("PasswordEncryption", "Varchar(50)")],
    has_one: &[("Member", super::MEMBER_CLASS)],
    has_many: &[],
    defaults: &[],
    extensions: &[],
    cascade_deletes: &[],
    many_many: &[],
    belongs_many_many: &[],
    many_many_through: &[],
};

/// `MemberPassword`: the DataObjectHooks of a member's previous password record.
pub struct MemberPassword;

impl MemberPassword {
    /// MemberPassword::log()
    pub fn log(ds: &DataStore, member: &DataObject) -> Result<(), OrmError> {
        let mut record = DataObject::create(ds, CLASS);
        record.set_field("MemberID", PhpValue::Int(member.id()));
        record.set_field("Password", member.get_field("Password"));
        record.set_field("PasswordEncryption", member.get_field("PasswordEncryption"));
        record.set_field("Salt", member.get_field("Salt"));
        record.write(ds)?;
        Ok(())
    }

    /// MemberPassword::checkPassword()
    pub fn check_password(record: &DataObject, pw: &str) -> bool {
        let hash = record.get_str("Password");
        match record.get_str("PasswordEncryption").as_str() {
            "blowfish" => bcrypt::verify(pw, &hash).unwrap_or(false),
            "none" | "" => hash == pw,
            a => password::encrypt(a, pw, &record.get_str("Salt")).is_some_and(|h| h == hash),
        }
    }

    /// `MemberPassword::get()->where(MemberID)->sort(['Created' => 'DESC', 'ID' => 'DESC'])->limit($count)`
    pub fn previous_passwords(ds: &DataStore, member_id: i64, count: usize) -> Vec<DataObject> {
        DataList::create(CLASS)
            .filter("MemberID", PhpValue::Int(member_id))
            .sort("Created", "DESC")
            .sort("ID", "DESC")
            .limit(count)
            .to_vec(ds)
            .unwrap_or_default()
    }
}

impl DataObjectHooks for MemberPassword {}
