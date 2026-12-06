//! Template globals of the CMS: AdminRootController (`$AdminURL`), Security (`$CurrentMember`) on top of the
//! site globals.

use std::rc::Rc;

use framework::orm::{get_str, DataStore};
use framework::security::Member;
use framework::view::globals::SiteGlobals;
use framework::view::render::{Globals, Renderer};
use framework::view::value::{Value, ViewData};
use sea_query::{Alias, Expr, ExprTrait, Query};

use crate::admin_root_controller::AdminRootController;

/// The template globals of the CMS: the site globals plus `$CurrentMember`, `$SecurityID` and `$AdminURL`.
pub struct AdminGlobals {
    /// The site-wide template globals.
    pub site: SiteGlobals,
    /// `$CurrentMember` (null when not logged in).
    pub current_member: Value,
    /// SecurityToken::getSecurityID() (`$SecurityID`)
    pub security_id: String,
}

impl AdminGlobals {
    /// Globals for the controller and the current member.
    pub fn new(controller: Value, store: &DataStore, member: Option<Rc<Member>>, env_type: &str) -> AdminGlobals {
        let current_member = match &member {
            Some(m) => Value::Obj(Rc::new(MemberView::load(store, m.clone()))),
            None => Value::Null,
        };
        AdminGlobals {
            site: SiteGlobals { controller, viewer: member, env_type: env_type.to_string() },
            current_member,
            security_id: String::new(),
        }
    }
}

impl Globals for AdminGlobals {
    fn global(&self, name: &str, args: &[Value], r: &Renderer) -> Option<Value> {
        match name {
            "adminurl" => Some(Value::text(AdminRootController::admin_url(&args.first().map(|a| a.raw(r)).unwrap_or_default()))),
            "currentmember" | "currentuser" => Some(self.current_member.clone()),
            "securityid" => Some(Value::text(self.security_id.as_str())),
            _ => self.site.global(name, args, r),
        }
    }
}

/// The current Member as template data (the fields the CMS templates use)
pub struct MemberView {
    /// The member.
    pub member: Rc<Member>,
    /// The member's `TempIDHash`.
    pub temp_id_hash: Option<String>,
    /// The member's `Locale`.
    pub locale: Option<String>,
}

impl MemberView {
    /// TempIDHash and Locale are not part of the authentication record: read them from Member
    pub fn load(store: &DataStore, member: Rc<Member>) -> MemberView {
        let q = Query::select()
            .columns([Alias::new("TempIDHash"), Alias::new("Locale")])
            .from(Alias::new("Member"))
            .and_where(Expr::col(Alias::new("ID")).eq(member.id))
            .to_owned();
        let rows = store.rows(&q);
        let row = rows.first();
        MemberView {
            temp_id_hash: row.and_then(|r| get_str(r, "TempIDHash")),
            locale: row.and_then(|r| get_str(r, "Locale")),
            member,
        }
    }
}

impl ViewData for MemberView {
    /// a template step: the database fields of the Member only as they are spelled, unless Member has them as
    /// methods
    fn lookup_as(&self, name: &str, orig: &str, args: &[Value], r: &Renderer) -> Option<Value> {
        if !framework::orm::template_field_methods::template_finds_field(framework::security::member::CLASS, name, orig) {
            return None;
        }
        self.lookup(name, args, r)
    }

    fn lookup(&self, name: &str, _args: &[Value], _r: &Renderer) -> Option<Value> {
        let m = &self.member;
        Some(match name {
            "id" => Value::Int(m.id),
            "firstname" => Value::opt_varchar(&m.first_name),
            "surname" => Value::opt_varchar(&m.surname),
            "email" => Value::opt_varchar(&m.email),
            "name" | "getname" => Value::varchar(m.name()),
            "title" | "gettitle" => Value::varchar(m.name()),
            "tempidhash" => Value::opt_varchar(&self.temp_id_hash),
            "locale" => Value::opt_varchar(&self.locale),
            _ => return None,
        })
    }

    fn for_template(&self, _r: &Renderer) -> String {
        String::new()
    }
}
