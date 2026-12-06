//! `SilverStripe\SessionManager\Extensions\MemberExtension`: has_many LoginSessions; updateCMSFields() shows a
//! SessionManagerField of the member's sessions to a viewer who may see them.

use framework::forms::field_list::FieldList;
use framework::forms::form_field::rc;
use framework::orm::DataStore;
use framework::php_serialize::PhpValue;
use framework::security::member_cms_fields::{MemberExtension as Extension, MemberRecord};
use framework::security::Member;
use framework::view::Engine;

use crate::form_fields::session_manager_field::SessionManagerField;
use crate::models::login_session::LoginSession;

/// The PHP class name of the extension.
pub const CLASS: &str = "SilverStripe\\SessionManager\\Extensions\\MemberExtension";

/// Member.session_login_help_url
pub const SESSION_LOGIN_HELP_URL: &str = "https://userhelp.silverstripe.org/en/6/managing_your_website/session_manager";

/// has_many
pub const HAS_MANY: &[(&str, &str)] = &[("LoginSessions", crate::models::login_session::CLASS)];

/// `MemberExtension` (Extension of Member): the session manager field in the member's CMS fields.
pub struct MemberExtension;

/// The extension instance registered with Member.
pub static INSTANCE: MemberExtension = MemberExtension;

/// The extension's ORM config (`has_many`)
pub struct MemberOrmExtension;

/// The ORM part of the extension registered with Member.
pub static ORM_INSTANCE: MemberOrmExtension = MemberOrmExtension;

impl framework::orm::data_object::Extension for MemberOrmExtension {
    fn extra_has_many(&self, _class: &str) -> Vec<(String, String)> {
        HAS_MANY.iter().map(|(n, c)| (n.to_string(), c.to_string())).collect()
    }
}

impl MemberExtension {
    /// `$member->LoginSessions()->first()` (default_sort LastAccessed DESC)
    fn first_login_session(ds: &DataStore, member_id: i64) -> Option<LoginSession> {
        let id = ds
            .prepared(
                "SELECT \"ID\" FROM \"LoginSession\" WHERE \"MemberID\" = ? ORDER BY \"LastAccessed\" DESC LIMIT 1",
                &[PhpValue::Int(member_id)],
            )
            .ok()?
            .first()?
            .first()?
            .1
            .to_int();
        LoginSession::by_id(ds, id)
    }
}

impl Extension for MemberExtension {
    fn update_cms_fields(&self, member: &MemberRecord, fields: &FieldList, e: &Engine, ds: &DataStore, current: Option<&Member>) {
        fields.remove_by_name("LoginSessions", false);
        if member.id() == 0 {
            // We're creating a new member
            return;
        }
        let Some(session) = Self::first_login_session(ds, member.id()) else { return };
        if !session.can_view(current) {
            // the first session's permissions are representative of the other sessions
            return;
        }
        let help_url = SESSION_LOGIN_HELP_URL;
        let link_text = if help_url.is_empty() { String::new() } else { e.t(&format!("{CLASS}.LEARN_MORE"), "Learn more", &[]) };
        let mut field = SessionManagerField::new(
            "LoginSessions",
            &e.t(&format!("{CLASS}.LOGIN_SESSIONS"), "Login sessions", &[]),
            PhpValue::Int(member.id()),
            &link_text,
            help_url,
        );
        field.load_data_from(member.id());
        field.load_login_sessions(ds, &e.i18n, current);
        let field = rc(field);
        field.borrow_mut().set_readonly(!session.can_delete(current));
        let _ = fields.add_field_to_tab("Root.Main", field, None);
    }
}
