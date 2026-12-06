//! `SilverStripe\SessionManager\FormFields\SessionManagerField`: the React list of a member's login sessions
//! (templates SessionManagerField.ss / _holder.ss, `schema.loginSessions` in the schema data).

use framework::forms::form_field::{casted_copy, lookup, rc, render_with, FieldRc, FormField, FormFieldTrait, Props, FORM_FIELD};
use framework::forms::readonly_field::ReadonlyField;
use framework::orm::DataStore;
use framework::php_serialize::PhpValue;
use framework::security::Member;
use framework::view::i18n::Translator;
use framework::view::render::Renderer;
use framework::view::value::Value;

use crate::controllers::login_session_controller::LoginSessionController;
use crate::models::login_session::LoginSession;

/// The PHP class name of the field.
pub const CLASS: &str = "SilverStripe\\SessionManager\\FormFields\\SessionManagerField";
const ANCESTRY: &[&str] = &[CLASS, FORM_FIELD];

/// `SessionManagerField`: a form field listing a member's login sessions.
#[derive(Clone)]
pub struct SessionManagerField {
    /// The FormField this field extends.
    pub form_field: FormField,
    title_link_text: String,
    title_link_href: String,
    /// the member of Form::getRecord() (Form::loadDataFrom() leaves the field value null: LoginSessions is a relation)
    record_member_id: i64,
    /// getLoginSessions() of the member (computed when the field is made: the request and the store are needed)
    login_sessions: PhpValue,
}

impl SessionManagerField {
    /// __construct($name, $title, $value, $titleLinkText, $titleLinkHref)
    pub fn new(name: &str, title: &str, value: PhpValue, title_link_text: &str, title_link_href: &str) -> SessionManagerField {
        let mut form_field = FormField::new(name, Some(PhpValue::str(title)));
        form_field.value = value;
        SessionManagerField {
            form_field,
            title_link_text: title_link_text.into(),
            title_link_href: title_link_href.into(),
            record_member_id: 0,
            login_sessions: PhpValue::list(vec![]),
        }
    }

    /// `SessionManagerField::getTitleLinkText()`.
    pub fn get_title_link_text(&self) -> &str {
        &self.title_link_text
    }

    /// `SessionManagerField::setTitleLinkText()`.
    pub fn set_title_link_text(&mut self, title_link_text: &str) -> &mut Self {
        self.title_link_text = title_link_text.into();
        self
    }

    /// `SessionManagerField::getTitleLinkHref()`.
    pub fn get_title_link_href(&self) -> &str {
        &self.title_link_href
    }

    /// `SessionManagerField::setTitleLinkHref()`.
    pub fn set_title_link_href(&mut self, title_link_href: &str) -> &mut Self {
        self.title_link_href = title_link_href.into();
        self
    }

    /// Form::loadDataFrom($member): the record of the form; the value becomes the (non-scalar) relation, kept null
    pub fn load_data_from(&mut self, member_id: i64) {
        self.record_member_id = member_id;
        self.form_field.value = PhpValue::Null;
    }

    /// The member of getSchemaDataDefaults() (the form's Member record when the value is empty, else the member of
    /// the value's ID) and its getLoginSessions()
    pub fn load_login_sessions(&mut self, store: &DataStore, t: &Translator, current: Option<&Member>) {
        let id = if !self.form_field.value.truthy() && self.record_member_id != 0 { self.record_member_id } else { self.form_field.value.to_int() };
        if let Some(member) = Member::by_id(store, id) {
            self.login_sessions = Self::get_login_sessions(store, t, &member, current);
        }
    }

    /// getLoginSessions(): the current sessions the viewer may see
    pub fn get_login_sessions(store: &DataStore, t: &Translator, member: &Member, current: Option<&Member>) -> PhpValue {
        let log_out_endpoint = LoginSessionController::link(None);
        let mut sessions = vec![];
        for s in LoginSession::get_current_sessions(store, member) {
            if !s.can_view(current) {
                continue;
            }
            let name = Member::by_id(store, s.member_id).map(|m| m.name()).unwrap_or_default();
            sessions.push(PhpValue::assoc(vec![
                ("ID", PhpValue::Int(s.id)),
                ("IPAddress", s.ip_address.clone().map(PhpValue::Str).unwrap_or(PhpValue::Null)),
                ("UserAgent", PhpValue::Str(s.get_friendly_user_agent(t))),
                ("IsCurrent", PhpValue::Bool(s.is_current_request())),
                ("Persistent", PhpValue::Int(s.persistent as i64)),
                ("Member", PhpValue::assoc(vec![("Name", PhpValue::Str(name))])),
                ("Created", PhpValue::Str(add_utc_offset(&s.created))),
                ("LastAccessed", PhpValue::Str(add_utc_offset(&s.last_accessed))),
                ("LogOutEndpoint", PhpValue::Str(log_out_endpoint.clone())),
            ]));
        }
        PhpValue::list(sessions)
    }
}

/// addUtcOffset(): the datetime with date('P') of the default timezone (UTC)
fn add_utc_offset(mysql_datetime: &str) -> String {
    format!("{mysql_datetime}+00:00")
}

impl FormFieldTrait for SessionManagerField {
    framework::form_field_boilerplate!(form_field);
    framework::form_field_clone!();

    fn class_ancestry(&self) -> &'static [&'static str] {
        ANCESTRY
    }

    fn lookup(&self, name: &str, args: &[Value], r: &Renderer) -> Option<Value> {
        match name {
            "titlelinktext" | "gettitlelinktext" => Some(Value::text(self.title_link_text.as_str())),
            "titlelinkhref" | "gettitlelinkhref" => Some(Value::text(self.title_link_href.as_str())),
            _ => lookup(self.as_dyn(), name, args, r),
        }
    }

    /// Field(): renderWith(SessionManagerField) – not trimmed like FormField::Field()
    fn field(&self, r: &Renderer, props: Props) -> String {
        render_with(self.as_dyn(), r, &[(CLASS.to_string(), None)], props)
    }

    /// getSchemaDataDefaults(): schema.loginSessions
    fn get_schema_data_defaults(&self) -> PhpValue {
        let defaults = framework::forms::form_field::get_schema_data_defaults(self.as_dyn());
        defaults.merge(&PhpValue::assoc(vec![("schema", PhpValue::assoc(vec![("loginSessions", self.login_sessions.clone())]))]))
    }

    /// FormField::performReadonlyTransformation(): castedCopy(ReadonlyField); the value Form::loadDataFrom() gave
    /// the field is the LoginSessions relation, which the ReadonlyField shows as ('none')
    fn perform_readonly_transformation(&self) -> FieldRc {
        let field = casted_copy(self, rc(ReadonlyField::new(&self.form_field.name, None, PhpValue::Null)));

        field.borrow_mut().set_readonly(true);
        field
    }
}
