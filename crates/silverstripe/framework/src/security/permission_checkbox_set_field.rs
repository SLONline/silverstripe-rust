//! `SilverStripe\Security\PermissionCheckboxSetField` – the permission codes of a set of groups
//! (or roles) as checkboxes, grouped by category.
//!
//! Field() reads the Permission / role rows of the records; the Rust field reads them when it is
//! created (`records` with their codes), as it has no store at render time.

use std::rc::Rc;

use super::permission::{Permission, PermissionCode, privileged_permissions};
use crate::core::convert::{htmlentities_compat, raw2att};
use crate::forms::form_field::{self, FieldRc, FormField, FormFieldTrait, Props};
use crate::orm::data_list::DataList;
use crate::orm::data_object::{DataObject, OrmError};
use crate::orm::data_object_schema::DataObjectSchema;
use crate::orm::DataStore;
use crate::php_serialize::PhpValue;
use crate::view::dbfield::raw2xml;
use crate::view::render::Renderer;
use crate::view::Engine;

/// PHP class name `SilverStripe\Security\PermissionCheckboxSetField`.
pub const CLASS: &str = "SilverStripe\\Security\\PermissionCheckboxSetField";
const ANCESTRY: &[&str] = &[CLASS, form_field::FORM_FIELD];

/// The codes a record contributes: `$record->$relation()` codes and, for a Group, the codes of
/// its roles and of its parents (with the "inherited from …" messages)
#[derive(Clone, Debug, Default)]
pub struct RecordCodes {
    /// uninherited code → "assigned to …" messages
    pub uninherited: Vec<(String, Vec<String>)>,
    /// inherited code → messages
    pub inherited: Vec<(String, Vec<String>)>,
}

fn add(map: &mut Vec<(String, Vec<String>)>, code: &str, msg: String) {
    match map.iter_mut().find(|(c, _)| c == code) {
        Some(e) => e.1.push(msg),
        None => map.push((code.to_string(), vec![msg])),
    }
}

#[derive(Clone)]
/// `PermissionCheckboxSetField`: checkboxes of the permission codes of groups / roles.
pub struct PermissionCheckboxSetField {
    /// The form field base.
    pub form_field: FormField,
    /// `$filterField`: the relation field of the permissions (e.g. `GroupID`).
    pub filter_field: String,
    /// `$managedClass`: the class whose permissions are edited.
    pub managed_class: String,
    /// `$this->records` (None = no records)
    pub records: Option<Rc<RecordCodes>>,
    /// how many records were given (`$this->records->count()`)
    pub record_count: usize,
    /// the codes of the form's record when it is a Group or a PermissionRole: Field() adds it to the
    /// records when the field has a form
    pub form_record: Option<Rc<RecordCodes>>,
    /// Permission::get_codes(true)
    pub source: Vec<(String, Vec<PermissionCode>)>,
    /// `PermissionCheckboxSetField::$hiddenPermissions`
    pub hidden_permissions: Vec<String>,
    /// Permission::check('ADMIN') for the current member
    pub current_is_admin: bool,
    /// whether the form record is a Member with ADMIN (the readonly icons)
    pub record_is_admin_member: bool,
    /// the translated help text of the readonly list
    user_permissions_intro: String,
}

/// The groups' records: Permission codes, role codes and the codes of the parent groups
pub fn group_record_codes(e: &Engine, ds: &DataStore, group_ids: &[i64], relation: &str) -> RecordCodes {
    let mut rc = RecordCodes::default();
    for id in group_ids {
        let Some(title) = group_title(ds, *id) else { continue };
        if relation == "Permissions" {
            for code in Permission::group_codes(ds, *id) {
                let msg = e.t("SilverStripe\\Security\\PermissionCheckboxSetField.AssignedTo", "assigned to \"{title}\"", &[("title", raw2xml(&title))]);
                add(&mut rc.uninherited, &code, msg);
            }
        }
        // Special case for Group records: inherited assignments from roles
        for (role, codes) in group_roles(ds, *id) {
            for code in codes {
                let msg = e.t("SilverStripe\\Security\\PermissionCheckboxSetField.FromRole", "inherited from role \"{title}\"", &[("title", raw2xml(&role))]);
                add(&mut rc.inherited, &code, msg);
            }
        }
        // ... and from parent groups
        for parent in group_ancestors(ds, *id) {
            let Some(parent_title) = group_title(ds, parent) else { continue };
            // PHP: `if (!$parent->Roles()->Count()) continue;` – a parent without roles is skipped entirely,
            // so not even its direct Permissions are inherited
            let roles = group_roles(ds, parent);
            if roles.is_empty() {
                continue;
            }
            for (role, codes) in roles {
                for code in codes {
                    let msg = e.t(
                        "SilverStripe\\Security\\PermissionCheckboxSetField.FromRoleOnGroup",
                        "inherited from role \"{roletitle}\" on group \"{grouptitle}\"",
                        &[("roletitle", raw2xml(&role)), ("grouptitle", raw2xml(&parent_title))],
                    );
                    add(&mut rc.inherited, &code, msg);
                }
            }
            for code in Permission::group_codes(ds, parent) {
                let msg = e.t("SilverStripe\\Security\\PermissionCheckboxSetField.FromGroup", "inherited from group \"{title}\"", &[("title", raw2xml(&parent_title))]);
                add(&mut rc.inherited, &code, msg);
            }
        }
    }
    rc
}

fn group_title(ds: &DataStore, id: i64) -> Option<String> {
    let rows = ds.prepared("SELECT \"Title\" FROM \"Group\" WHERE \"ID\" = ?", &[PhpValue::Int(id)]).ok()?;
    rows.first().map(|r| r.first().map(|(_, v)| v.to_php_string()).unwrap_or_default())
}

/// `$group->Roles()` with each role's `Codes()`
fn group_roles(ds: &DataStore, id: i64) -> Vec<(String, Vec<String>)> {
    let roles = ds
        .prepared(
            "SELECT \"PermissionRole\".\"ID\", \"PermissionRole\".\"Title\" FROM \"PermissionRole\" INNER JOIN \"Group_Roles\" ON \"Group_Roles\".\"PermissionRoleID\" = \"PermissionRole\".\"ID\" WHERE \"Group_Roles\".\"GroupID\" = ? ORDER BY \"PermissionRole\".\"Title\"",
            &[PhpValue::Int(id)],
        )
        .unwrap_or_default();
    roles
        .iter()
        .map(|r| {
            let role_id = r.first().map(|(_, v)| v.to_int()).unwrap_or(0);
            let title = r.get(1).map(|(_, v)| v.to_php_string()).unwrap_or_default();
            let codes = ds
                .prepared("SELECT \"Code\" FROM \"PermissionRoleCode\" WHERE \"RoleID\" = ? ORDER BY \"ID\"", &[PhpValue::Int(role_id)])
                .unwrap_or_default()
                .iter()
                .filter_map(|c| c.first().map(|(_, v)| v.to_php_string()))
                .collect();
            (title, codes)
        })
        .collect()
}

/// Hierarchy::getAncestors(): the parent, its parent …
fn group_ancestors(ds: &DataStore, id: i64) -> Vec<i64> {
    let mut out = vec![];
    let mut current = id;
    loop {
        let parent = ds
            .prepared("SELECT \"ParentID\" FROM \"Group\" WHERE \"ID\" = ?", &[PhpValue::Int(current)])
            .ok()
            .and_then(|r| r.first().and_then(|r| r.first()).map(|(_, v)| v.to_int()))
            .unwrap_or(0);
        if parent == 0 || out.contains(&parent) || parent == id {
            break;
        }
        out.push(parent);
        current = parent;
    }
    out
}

impl PermissionCheckboxSetField {
    /// PermissionCheckboxSetField::__construct($name, $title, $managedClass, $filterField, $records)
    pub fn new(
        e: &Engine,
        ds: &DataStore,
        name: &str,
        title: Option<PhpValue>,
        managed_class: &str,
        filter_field: &str,
        records: Option<(Rc<RecordCodes>, usize)>,
        current_is_admin: bool,
    ) -> PermissionCheckboxSetField {
        let (records, record_count) = match records {
            Some((r, n)) => (Some(r), n),
            None => (None, 0),
        };
        PermissionCheckboxSetField {
            form_field: FormField::new(name, title),
            filter_field: filter_field.to_string(),
            managed_class: managed_class.to_string(),
            records,
            record_count,
            form_record: None,
            // Get all available codes in the system as a categorized nested array
            source: Permission::get_codes(e, ds),
            hidden_permissions: vec![],
            current_is_admin,
            record_is_admin_member: false,
            user_permissions_intro: e.t(
                "SilverStripe\\Security\\Permission.UserPermissionsIntro",
                "Assigning groups to this user will adjust the permissions they have. See the groups section for details of permissions on individual groups.",
                &[],
            ),
        }
    }

    /// setHiddenPermissions()
    pub fn set_hidden_permissions(&mut self, codes: Vec<String>) {
        self.hidden_permissions = codes;
    }

    /// getHiddenPermissions()
    pub fn get_hidden_permissions(&self) -> &Vec<String> {
        &self.hidden_permissions
    }
}

/// PermissionCheckboxSetField::Field()
pub fn field(this: &dyn FormFieldTrait, f: &PermissionCheckboxSetField) -> String {
    let empty = RecordCodes::default();
    // Get existing values from the form record (the records do not include it here)
    let form_record = f.form_record.as_ref().filter(|_| f.records.is_none() && this.base().get_form().is_some());
    let codes = f.records.as_deref().or(form_record.map(|r| r.as_ref())).unwrap_or(&empty);
    let readonly = this.base().readonly;
    let id = this.id();
    let name = &this.base().name;
    let mut odd = 0;
    let mut options = String::new();
    let has_multiple_records = f.record_count + usize::from(form_record.is_some()) > 1;
    // Permission.hidden_permissions is empty
    for (category, permissions) in &f.source {
        options.push_str(&format!("<li><h5>{}</h5></li>", raw2xml(category)));
        for permission in permissions {
            let code = &permission.code;
            if f.hidden_permissions.contains(code) {
                continue;
            }
            let value = raw2xml(&permission.name);
            odd = (odd + 1) % 2;
            let mut extra_class = if odd == 1 { "odd".to_string() } else { "even".to_string() };
            extra_class.push_str(&format!(" val{}", raw2att(&code.replace(' ', "").replace('\\', "-"))));
            let item_id = format!("{id}_{}", code.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>());
            let uninherited = codes.uninherited.iter().find(|(c, _)| c == code);
            let inherited = codes.inherited.iter().find(|(c, _)| c == code);
            let checked = if uninherited.is_some() || inherited.is_some() { " checked=\"checked\"" } else { "" };
            let title = match &permission.help {
                Some(h) if !h.is_empty() => format!("title=\"{}\" ", htmlentities_compat(h)),
                _ => String::new(),
            };
            let mut disabled = "";
            let mut inherit_message = String::new();
            if let Some((_, msgs)) = inherited {
                // disable inherited codes, as any saving logic would be too complicate to express in this interface
                disabled = " disabled=\"true\"";
                inherit_message = format!(" ({})", msgs.join(", "));
            } else if has_multiple_records {
                if let Some((_, msgs)) = uninherited {
                    inherit_message = format!(" ({})", msgs.join(", "));
                }
            }
            // Disallow modification of "privileged" permissions unless currently logged-in user is an admin
            if !f.current_is_admin && privileged_permissions().iter().any(|p| p == code.as_str()) {
                disabled = " disabled=\"true\"";
            }
            if readonly {
                disabled = " disabled=\"true\"";
            }
            let inherit_message = format!("<small>{inherit_message}</small>");
            let att_code = raw2att(code);
            if readonly {
                let mut icon = if checked.is_empty() { "cancel-circled" } else { "check-mark-circle" };
                // Inherited codes are shown as a gray x
                if f.record_is_admin_member && code != "ADMIN" {
                    icon = "plus-circled";
                }
                options.push_str(&format!(
                    "<li class=\"{extra_class}\"><input id=\"{item_id}\"{disabled} name=\"{name}[{att_code}]\" type=\"checkbox\" value=\"{att_code}\"{checked} class=\"checkbox\" /><label class=\"form-label\" {title}for=\"{item_id}\"><span class=\"font-icon-{icon}\" aria-hidden=\"true\"></span>{value}{inherit_message}</label></li>\n"
                ));
            } else {
                options.push_str(&format!(
                    "<li class=\"{extra_class}\"><input id=\"{item_id}\"{disabled} name=\"{name}[{att_code}]\" type=\"checkbox\" value=\"{att_code}\"{checked} class=\"checkbox\" /><label class=\"form-label\" {title}for=\"{item_id}\">{value}{inherit_message}</label></li>\n"
                ));
            }
        }
    }
    if readonly {
        format!("<ul id=\"{id}\" class=\"optionset checkboxsetfield{}\">\n<li class=\"help\">{}</li>{options}</ul>\n", this.extra_class(), f.user_permissions_intro)
    } else {
        format!("<ul id=\"{id}\" class=\"optionset checkboxsetfield{}\">\n{options}</ul>\n", this.extra_class())
    }
}

/// PermissionCheckboxSetField::performReadonlyTransformation(): a new PermissionCheckboxSetField_Readonly
/// with the same records (and no form)
pub fn perform_readonly_transformation(f: &PermissionCheckboxSetField) -> FieldRc {
    let mut copy = f.clone();
    copy.form_field = FormField::new(&f.form_field.name, Some(f.form_field.title.clone()));
    copy.record_is_admin_member = false;
    // the readonly field has no form, so no form record
    copy.form_record = None;
    let mut ro = super::permission_checkbox_set_field_readonly::PermissionCheckboxSetFieldReadonly { parent: copy };
    ro.parent.form_field.readonly = true;
    form_field::rc(ro)
}

impl FormFieldTrait for PermissionCheckboxSetField {
    crate::form_field_boilerplate!(form_field);
    crate::form_field_clone!();

    fn class_ancestry(&self) -> &'static [&'static str] {
        ANCESTRY
    }
    fn field(&self, _r: &Renderer, _props: Props) -> String {
        field(self, self)
    }
    fn perform_readonly_transformation(&self) -> FieldRc {
        perform_readonly_transformation(self)
    }
    /// PermissionCheckboxSetField::saveInto(): the record's permissions are deleted and the checked codes the
    /// field offered are written again (privileged codes only for an ADMIN)
    fn save_into(&self, ds: &DataStore, record: &mut DataObject) -> Result<(), OrmError> {
        let fieldname = self.get_name();
        let mut value = self.form_field.value.clone();
        // Remove all "privileged" permissions if the currently logged-in user is not an admin
        if value.is_array() && !self.current_is_admin {
            for code in privileged_permissions() {
                value.remove(&code);
            }
        }
        // remove all permissions and re-add them afterwards (an unsaved record has none)
        if record.id() != 0 {
            for mut permission in DataList::create(&self.managed_class).filter(&self.filter_field, PhpValue::Int(record.id())).to_vec(ds)? {
                permission.delete(ds)?;
            }
        }
        if !fieldname.is_empty()
            && (DataObjectSchema::has_many_component(record.class(), &fieldname).is_some() || DataObjectSchema::many_many_component(record.class(), &fieldname).is_some())
        {
            if record.id() == 0 {
                record.write(ds)?; // We need a record ID to write permissions
            }
            if value.is_array() {
                // the allow-list of codes this field actually offered
                let valid_codes: Vec<&str> = self.source.iter().flat_map(|(_, codes)| codes.iter().map(|c| c.code.as_str())).collect();
                for (id, v) in value.entries() {
                    let id = id.to_value().to_php_string();
                    if v.truthy() && valid_codes.contains(&id.as_str()) {
                        let mut perm = DataObject::create(ds, &self.managed_class);
                        perm.set_field(&self.filter_field, PhpValue::Int(record.id()));
                        perm.set_field("Code", PhpValue::Str(id));
                        perm.write(ds)?;
                    }
                }
            }
        }
        Ok(())
    }
    fn saves_relation(&self, _record: &DataObject) -> bool {
        true
    }
}
