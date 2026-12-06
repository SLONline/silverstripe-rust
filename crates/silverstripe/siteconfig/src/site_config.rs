//! `SilverStripe\SiteConfig\SiteConfig` (siteconfig/code/SiteConfig.php): the ORM class, the record read for templates
//! (`$SiteConfig`), the permission checks of the site root, getCMSFields() of the Settings section,
//! requireDefaultRecords() / make_site_config() and providePermissions().
//!
//! The project registers no SiteConfig extensions, so extendedCan() and the `updateCMSFields` extension point
//! never change a result (they are not ported).

use std::cell::RefCell;
use std::rc::Rc;

use admin::left_and_main::{EditFormRecord, LeftAndMain};
use framework::forms::field_list::FieldList;
use framework::forms::form_field::{rc, FieldRc, FormFieldTrait};
use framework::forms::hidden_field::HiddenField;
use framework::forms::listbox_field::ListboxField;
use framework::forms::optionset_field::OptionsetField;
use framework::forms::searchable_multi_dropdown_field::{SearchableDropdownSource, SearchableMultiDropdownField};
use framework::forms::tab::Tab;
use framework::forms::tab_set::TabSet;
use framework::forms::text_field::TextField;
use framework::orm::data_list::DataList;
use framework::orm::data_object::{DataObject, DataObjectHooks, OrmError};
use framework::orm::data_object_schema::{ClassSpec, DataObjectSchema, Lit, DATA_OBJECT};
use framework::orm::many_many_list::ManyManyList;
use framework::orm::{get_i64, get_str, DataStore};
use framework::php_serialize::{Key, PhpValue};
use framework::security::inherited_permissions::{ONLY_THESE_MEMBERS, ONLY_THESE_USERS};
use framework::security::permission::PermissionDef;
use framework::security::Member;
use framework::view::i18n::Translator;
use framework::view::render::Renderer;
use framework::view::value::{Value, ViewData};
use framework::view::Engine;
use sea_query::{Alias, Order, Query};

use crate::access_sources::{all_groups, group_breadcrumbs, groups_by_permission, MemberSource};

/// The PHP class name of SiteConfig.
pub const CLASS: &str = "SilverStripe\\SiteConfig\\SiteConfig";
const SITE_TREE: &str = "SilverStripe\\CMS\\Model\\SiteTree";

/// SiteConfig.required_permission: the default permission to check for 'LoggedInUsers' to create or edit pages
pub fn required_permission() -> Vec<String> {
    framework::core::config::config::Config::for_class("SilverStripe\\SiteConfig\\SiteConfig").get_strings("required_permission")
}

/// SiteConfig DataObject config (the write side).
pub static SPEC: ClassSpec = ClassSpec {
    class: CLASS,
    parent: DATA_OBJECT,
    table_name: Some("SiteConfig"),
    db: &[
        ("Title", "Varchar(255)"),
        ("Tagline", "Varchar(255)"),
        ("CanViewType", "Enum('Anyone, LoggedInUsers, OnlyTheseUsers, OnlyTheseMembers', 'Anyone')"),
        ("CanEditType", "Enum('LoggedInUsers, OnlyTheseUsers, OnlyTheseMembers', 'LoggedInUsers')"),
        ("CanCreateTopLevelType", "Enum('LoggedInUsers, OnlyTheseUsers, OnlyTheseMembers', 'LoggedInUsers')"),
    ],
    has_one: &[],
    has_many: &[],
    defaults: &[("CanViewType", Lit::Str("Anyone")), ("CanEditType", Lit::Str("LoggedInUsers")), ("CanCreateTopLevelType", Lit::Str("LoggedInUsers"))],
    extensions: &[],
    cascade_deletes: &[],
    many_many: &[
        ("ViewerGroups", "SilverStripe\\Security\\Group"),
        ("EditorGroups", "SilverStripe\\Security\\Group"),
        ("CreateTopLevelGroups", "SilverStripe\\Security\\Group"),
        ("ViewerMembers", "SilverStripe\\Security\\Member"),
        ("EditorMembers", "SilverStripe\\Security\\Member"),
        ("CreateTopLevelMembers", "SilverStripe\\Security\\Member"),
    ],
    belongs_many_many: &[],
    many_many_through: &[],
};

/// The overridden DataObject methods of SiteConfig (none of the write hooks)
pub struct SiteConfigHooks;
impl DataObjectHooks for SiteConfigHooks {
    /// SiteConfig::requireDefaultRecords() (dev/build): the messages through DB::alteration_message()
    fn require_default_records(&self, ds: &DataStore, _class: &str) -> Result<(), OrmError> {
        let i18n = Translator::load("en_US", &framework::view::i18n::lang_dirs(&ds.base_path, &["themes/startup-theme"]));
        for (message, ty) in SiteConfig::require_default_records(ds, &i18n)? {
            framework::orm::db::DB::alteration_message(&message, ty);
        }
        Ok(())
    }
}
/// The SiteConfig ORM hooks (`DataObjectHooks`).
pub static HOOKS: SiteConfigHooks = SiteConfigHooks;

/// SiteConfig.many_many relation names (in the order of the access fields)
pub const MANY_MANY: &[&str] = &["ViewerGroups", "EditorGroups", "CreateTopLevelGroups", "ViewerMembers", "EditorMembers", "CreateTopLevelMembers"];

/// `$siteConfig->$relation()` of the record with this ID
fn many_many_list(id: i64, relation: &str) -> Option<ManyManyList> {
    let c = DataObjectSchema::many_many_component(CLASS, relation)?;
    let extra_fields = DataObjectSchema::many_many_extra_fields_for_component(CLASS, relation).unwrap_or_default();
    Some(ManyManyList::new(&c.child_class, &c.join, &c.child_field, &c.parent_field, extra_fields).for_foreign_id(id))
}

/// The `$relation()` IDs of a many_many relation of the record (the related records that exist)
pub fn relation_ids(store: &DataStore, id: i64, relation: &str) -> Vec<i64> {
    many_many_list(id, relation).and_then(|l| l.column_ids(store).ok()).unwrap_or_default()
}

/// ManyManyList::setByIDList()
pub fn set_by_id_list(store: &DataStore, id: i64, relation: &str, ids: &[i64]) {
    if let Some(l) = many_many_list(id, relation) {
        let _ = l.set_by_id_list(store, ids);
    }
}

/// A SiteConfig record as read for the site (`SiteConfig::current_site_config()`)
#[derive(Debug, Clone)]
pub struct SiteConfig {
    /// `ID`.
    pub id: i64,
    /// `ClassName`.
    pub class_name: Option<String>,
    /// `LastEdited`.
    pub last_edited: Option<String>,
    /// `Created`.
    pub created: Option<String>,
    /// `Title`: the site name.
    pub title: Option<String>,
    /// `Tagline`: the site tagline or slogan.
    pub tagline: Option<String>,
    /// `CanViewType`: who can view pages (`Anyone`, `LoggedInUsers`, `OnlyTheseUsers`, `OnlyTheseMembers`).
    pub can_view_type: Option<String>,
    /// `CanEditType`: who can edit pages.
    pub can_edit_type: Option<String>,
    /// `CanCreateTopLevelType`: who can create pages at the root of the site tree.
    pub can_create_top_level_type: Option<String>,
}

#[derive(Default)]
struct SiteConfigCache(RefCell<Option<Rc<SiteConfig>>>);

impl SiteConfig {
    /// The record of a SiteConfig DataObject
    pub fn from_object(obj: &DataObject) -> SiteConfig {
        let s = |f: &str| match obj.get_field(f) {
            PhpValue::Null => None,
            v => Some(v.to_php_string()),
        };
        SiteConfig {
            id: obj.id(),
            class_name: s("ClassName"),
            last_edited: s("LastEdited"),
            created: s("Created"),
            title: s("Title"),
            tagline: s("Tagline"),
            can_view_type: s("CanViewType"),
            can_edit_type: s("CanEditType"),
            can_create_top_level_type: s("CanCreateTopLevelType"),
        }
    }

    /// `SiteConfig::get()->setUseCache(true)->first()`
    pub fn first(store: &DataStore) -> Option<SiteConfig> {
        let q = Query::select()
            .column(sea_query::Asterisk)
            .from(Alias::new("SiteConfig"))
            .order_by(Alias::new("ID"), Order::Asc)
            .limit(1)
            .to_owned();
        store.rows(&q).first().map(|r| SiteConfig {
            id: get_i64(r, "ID"),
            class_name: get_str(r, "ClassName"),
            last_edited: get_str(r, "LastEdited"),
            created: get_str(r, "Created"),
            title: get_str(r, "Title"),
            tagline: get_str(r, "Tagline"),
            can_view_type: get_str(r, "CanViewType"),
            can_edit_type: get_str(r, "CanEditType"),
            can_create_top_level_type: get_str(r, "CanCreateTopLevelType"),
        })
    }

    /// SiteConfig::populateDefaults(): Title and Tagline from the language file, then the `defaults` config
    pub fn populate_defaults(store: &DataStore, obj: &mut DataObject, i18n: &Translator) {
        obj.set(store, "Title", PhpValue::Str(i18n.t(&format!("{CLASS}.SITENAMEDEFAULT"), "Your Site Name", &[])));
        obj.set(store, "Tagline", PhpValue::Str(i18n.t(&format!("{CLASS}.TAGLINEDEFAULT"), "your tagline here", &[])));
        // Allow these defaults to be overridden
        obj.populate_defaults(store);
    }

    /// `SiteConfig::create()`
    pub fn create(store: &DataStore, i18n: &Translator) -> DataObject {
        let mut obj = DataObject::create(store, CLASS);
        // DataObject::create() ran parent::populateDefaults(); SiteConfig::populateDefaults() sets Title and Tagline
        // first, which the defaults config (without Title and Tagline) leaves as they are
        Self::populate_defaults(store, &mut obj, i18n);
        obj
    }

    /// SiteConfig::current_site_config(): the current site's SiteConfig, a new one through make_site_config() if
    /// none is found
    pub fn current_site_config(store: &DataStore, i18n: &Translator) -> Result<SiteConfig, OrmError> {
        match Self::first(store) {
            Some(sc) => Ok(sc),
            None => Self::make_site_config(store, i18n).map(|o| SiteConfig::from_object(&o)),
        }
    }

    /// SiteConfig::requireDefaultRecords(): a default SiteConfig record if none exists; the
    /// DB::alteration_message() lines
    pub fn require_default_records(store: &DataStore, i18n: &Translator) -> Result<Vec<(String, &'static str)>, OrmError> {
        // parent::requireDefaultRecords(): SiteConfig has no `default_records`
        let mut messages = vec![];
        if Self::first(store).is_none() {
            Self::make_site_config(store, i18n)?;
            messages.push(("Added default site config".to_string(), "created"));
        }
        Ok(messages)
    }

    /// SiteConfig::make_site_config(): a SiteConfig with the defaults from the language file
    pub fn make_site_config(store: &DataStore, i18n: &Translator) -> Result<DataObject, OrmError> {
        let mut config = Self::create(store, i18n);
        config.write(store)?;
        store.cache::<SiteConfigCache>().0.borrow_mut().take();
        Ok(config)
    }

    /// SiteConfig::CMSEditLink(): SiteConfigLeftAndMain::singleton()->Link()
    pub fn cms_edit_link() -> String {
        crate::site_config_left_and_main::CLASS.link("")
    }

    /// `$this->$relation()->filter('ID', $member->ID)->count() > 0` / `$member->inGroups($this->$relation())`
    fn related(&self, store: &DataStore, relation: &str) -> Vec<i64> {
        relation_ids(store, self.id, relation)
    }

    /// SiteConfig::canView(): all that can edit it can also view it
    pub fn can_view(&self, member: Option<&Member>) -> bool {
        self.can_edit(member)
    }

    /// SiteConfig::canViewPages(): only called when a page is set to Inherit with nothing to inherit from
    pub fn can_view_pages(&self, store: &DataStore, member: Option<&Member>) -> bool {
        if member.is_some_and(|m| m.has_permission(&["ADMIN"])) {
            return true;
        }
        let ty = self.can_view_type.as_deref().unwrap_or("");
        if ty.is_empty() || ty == "Anyone" {
            return true;
        }
        let Some(member) = member else { return false };
        // check for any logged-in users
        if ty == "LoggedInUsers" {
            return true;
        }
        // check for specific groups
        if ty == ONLY_THESE_USERS && member.in_groups(&self.related(store, "ViewerGroups")) {
            return true;
        }
        // check for specific users
        ty == ONLY_THESE_MEMBERS && self.related(store, "ViewerMembers").contains(&member.id)
    }

    /// The checks shared by canEditPages() and canCreateTopLevel() for a `Can…Type` value
    fn check_type(&self, store: &DataStore, member: Option<&Member>, ty: &str, groups: &str, members: &str) -> bool {
        if member.is_some_and(|m| m.has_permission(&["ADMIN"])) {
            return true;
        }
        // check for any logged-in users with CMS access (Permission::checkMember(null, …) is false)
        if ty == "LoggedInUsers" && member.is_some_and(|m| m.has_permission(&required_permission().iter().map(String::as_str).collect::<Vec<_>>())) {
            return true;
        }
        let Some(member) = member else { return false };
        // check for specific groups
        if ty == ONLY_THESE_USERS && member.in_groups(&self.related(store, groups)) {
            return true;
        }
        // check for specific users
        ty == ONLY_THESE_MEMBERS && self.related(store, members).contains(&member.id)
    }

    /// SiteConfig::canEditPages(): only called when a page is set to Inherit with nothing to inherit from, or on
    /// new records without a parent
    pub fn can_edit_pages(&self, store: &DataStore, member: Option<&Member>) -> bool {
        self.check_type(store, member, self.can_edit_type.as_deref().unwrap_or(""), "EditorGroups", "EditorMembers")
    }

    /// SiteConfig::canEdit(): EDIT_SITECONFIG
    pub fn can_edit(&self, member: Option<&Member>) -> bool {
        member.is_some_and(|m| m.has_permission(&["EDIT_SITECONFIG"]))
    }

    /// SiteConfig::canDelete()
    pub fn can_delete(&self, _member: Option<&Member>) -> bool {
        false
    }

    /// SiteConfig::canCreateTopLevel(): can a user create pages in the root of this site?
    pub fn can_create_top_level(&self, store: &DataStore, member: Option<&Member>) -> bool {
        self.check_type(store, member, self.can_create_top_level_type.as_deref().unwrap_or(""), "CreateTopLevelGroups", "CreateTopLevelMembers")
    }

    /// SiteConfig::providePermissions()
    pub fn provide_permissions(i18n: &Translator) -> Vec<PermissionDef> {
        vec![PermissionDef::new(
            "EDIT_SITECONFIG",
            i18n.t(&format!("{CLASS}.EDIT_PERMISSION"), "Manage site configuration", &[]),
            i18n.t("SilverStripe\\Security\\Permission.PERMISSIONS_CATEGORY", "Roles and access permissions", &[]),
            Some(i18n.t(&format!("{CLASS}.EDIT_PERMISSION_HELP"), "Ability to edit global access settings/top-level page permissions.", &[])),
            400,
        )]
    }

    /// SiteConfig::get_template_global_variables(): `$SiteConfig` in all templates
    pub fn get_template_global_variables() -> &'static [(&'static str, &'static str)] {
        &[("SiteConfig", "current_site_config")]
    }
}

/// SiteConfig lookups of the request's data store.
pub trait SiteConfigStore {
    /// SiteConfig::current_site_config() of the request (cached; without a record: the unsaved defaults)
    fn site_config(&self) -> Rc<SiteConfig>;
    /// SiteConfig::canViewPages() for the current user
    fn can_view_pages(&self) -> bool;
}

impl SiteConfigStore for DataStore {
    fn site_config(&self) -> Rc<SiteConfig> {
        let cache = self.cache::<SiteConfigCache>();
        if let Some(sc) = cache.0.borrow().as_ref() {
            return sc.clone();
        }
        // Rust difference: a read without a SiteConfig row does not write one (make_site_config() needs the
        // request's translator); dev/build (require_default_records) always creates it
        let sc = Rc::new(SiteConfig::first(self).unwrap_or_else(|| {
            SiteConfig::from_object(&SiteConfig::create(self, &Translator::load("en_US", &[])))
        }));
        *cache.0.borrow_mut() = Some(sc.clone());
        sc
    }

    fn can_view_pages(&self) -> bool {
        self.site_config().can_view_pages(self, self.viewer.as_deref())
    }
}

/// `$SiteConfig` in templates
pub struct SiteConfigData(pub Rc<SiteConfig>);

impl ViewData for SiteConfigData {
    /// a template step: the database fields only as they are spelled, unless SiteConfig has them as methods
    fn lookup_as(&self, name: &str, orig: &str, args: &[Value], r: &Renderer) -> Option<Value> {
        let class = self.0.class_name.as_deref().unwrap_or(CLASS);
        if !framework::orm::template_field_methods::template_finds_field(class, name, orig) {
            return None;
        }
        self.lookup(name, args, r)
    }

    fn lookup(&self, name: &str, _args: &[Value], _r: &Renderer) -> Option<Value> {
        let sc = &self.0;
        Some(match name {
            "id" => Value::Int(sc.id),
            "classname" | "recordclassname" => Value::opt_text(&sc.class_name),
            "lastedited" => Value::opt_text(&sc.last_edited),
            "created" => Value::opt_text(&sc.created),
            // SiteConfig.db: Title, Tagline are Varchar(255)
            "title" => Value::opt_varchar(&sc.title),
            "tagline" => Value::opt_varchar(&sc.tagline),
            "canviewtype" => Value::opt_text(&sc.can_view_type),
            "canedittype" => Value::opt_text(&sc.can_edit_type),
            "cancreatetopleveltype" => Value::opt_text(&sc.can_create_top_level_type),
            "cmseditlink" => Value::text(SiteConfig::cms_edit_link()),
            _ => return None,
        })
    }
}

/// The SiteConfig record of the Settings section
pub struct SiteConfigRecord {
    /// The SiteConfig record.
    pub obj: DataObject,
    /// The Settings controller the record is edited in.
    pub controller: Rc<LeftAndMain>,
}

impl SiteConfigRecord {
    /// SingleRecordAdmin::getSingleRecord(): the first SiteConfig
    pub fn load(c: &Rc<LeftAndMain>) -> Option<SiteConfigRecord> {
        let obj = DataList::create(CLASS).first(&c.st.store).ok().flatten()?;
        Some(SiteConfigRecord { obj, controller: c.clone() })
    }

    /// `DataObject::get(SiteConfig)->byID($id)`
    pub fn by_id(c: &Rc<LeftAndMain>, id: i64) -> Option<SiteConfigRecord> {
        let obj = DataObject::get_by_id(&c.st.store, CLASS, id).ok().flatten()?;
        Some(SiteConfigRecord { obj, controller: c.clone() })
    }

    fn site_config(&self) -> SiteConfig {
        SiteConfig::from_object(&self.obj)
    }

    /// SiteConfig::getCMSFields()
    pub fn get_cms_fields(&self, e: &Engine) -> FieldList {
        let store = &self.controller.st.store;
        let t = |key: &str, default: &str| e.translate(&format!("{CLASS}.{key}"), default);
        let st = |key: &str, default: &str| e.translate(&format!("{SITE_TREE}.{key}"), default);
        let title = |s: String| Some(PhpValue::Str(s));
        // $mapFn: ID => getBreadcrumbs(' > '), asort()
        let sort_map = |mut map: Vec<(i64, String)>| {
            map.sort_by(|a, b| a.1.cmp(&b.1));
            map
        };
        let groups = all_groups(store);
        let mut group_ids: Vec<i64> = groups.iter().map(|g| g.0).collect();
        group_ids.sort();
        let groups_map = sort_map(group_ids.iter().map(|id| (*id, group_breadcrumbs(&groups, *id, " > "))).collect());
        let view_all_groups_map = sort_map(groups_by_permission(store, &["SITETREE_VIEW_ALL", "ADMIN"]));
        let edit_all_groups_map = sort_map(groups_by_permission(store, &["SITETREE_EDIT_ALL", "ADMIN"]));
        let source = PhpValue::Array(groups_map.iter().map(|(id, t)| (Key::Int(*id), PhpValue::Str(t.clone()))).collect());
        let placeholder = st("GroupPlaceholder", "Click to select group");
        let listbox = |name: &str, label: String| {
            let mut f = ListboxField::new(name, title(label), source.clone(), PhpValue::Null, PhpValue::Null);
            f.base_mut().set_attribute("data-placeholder", PhpValue::Str(placeholder.clone()));
            rc(f)
        };
        let member_source: Rc<dyn SearchableDropdownSource> = Rc::new(MemberSource { controller: self.controller.clone() });
        let members = |name: &str, label: String| {
            let mut f = SearchableMultiDropdownField::new(&e.i18n, name, title(label), Some(member_source.clone()), PhpValue::Null, "Title");
            f.set_is_lazy_loaded(true);
            rc(f)
        };
        let optionset = |name: &str, label: String| rc(OptionsetField::new(name, title(label), PhpValue::arr(), PhpValue::Null));

        let title_field = rc(TextField::new("Title", title(t("SITETITLE", "Site title")), PhpValue::Null, None));
        let tagline_field = rc(TextField::new("Tagline", title(t("SITETAGLINE", "Site Tagline/Slogan")), PhpValue::Null, None));
        let viewers_options_field = optionset("CanViewType", t("VIEWHEADER", "Who can view pages on this site?"));
        let viewer_groups_field = listbox("ViewerGroups", st("VIEWERGROUPS", "Viewer Groups"));
        let viewer_members_field = members("ViewerMembers", t("VIEWERMEMBERS", "Viewer Users"));
        let editors_options_field = optionset("CanEditType", t("EDITHEADER", "Who can edit pages on this site?"));
        let editor_groups_field = listbox("EditorGroups", st("EDITORGROUPS", "Editor Groups"));
        let editor_members_field = members("EditorMembers", t("EDITORMEMBERS", "Editor Users"));
        let top_level_options_field = optionset("CanCreateTopLevelType", t("TOPLEVELCREATE", "Who can create pages in the root of the site?"));
        let top_level_groups_field = listbox("CreateTopLevelGroups", t("TOPLEVELCREATORGROUPS2", "Top level creator groups"));
        let top_level_members_field = members("CreateTopLevelMembers", t("TOPLEVELCREATORUSERS", "Top level creator users"));

        let tab_main = rc(Tab::new("Main", None, vec![title_field, tagline_field]));
        let tab_access = rc(Tab::new(
            "Access",
            None,
            vec![
                viewers_options_field.clone(),
                viewer_groups_field.clone(),
                viewer_members_field,
                editors_options_field.clone(),
                editor_groups_field.clone(),
                editor_members_field,
                top_level_options_field.clone(),
                top_level_groups_field,
                top_level_members_field,
            ],
        ));
        let fields = FieldList::new(vec![
            rc(TabSet::new("Root", None, vec![tab_main.clone(), tab_access.clone()])),
            rc(HiddenField::new("ID", None, PhpValue::Null)),
        ]);

        let to_source = |s: &[(&str, String)]| PhpValue::assoc(s.iter().map(|(k, v)| (*k, PhpValue::Str(v.clone()))).collect());
        set_source(
            &viewers_options_field,
            to_source(&[
                ("Anyone", st("ACCESSANYONE", "Anyone")),
                ("LoggedInUsers", st("ACCESSLOGGEDIN", "Logged-in users")),
                (ONLY_THESE_USERS, st("ACCESSONLYTHESE", "Only these groups (choose from list)")),
                (ONLY_THESE_MEMBERS, t("ACCESSONLYTHESEMEMBERS", "Only these users (choose from list)")),
            ]),
        );
        let group_list = |map: &[(i64, String)]| map.iter().map(|(_, b)| b.clone()).collect::<Vec<_>>().join(", ");
        if !view_all_groups_map.is_empty() {
            viewer_groups_field.borrow_mut().base_mut().description = Some(e.t(
                &format!("{SITE_TREE}.VIEWER_GROUPS_FIELD_DESC"),
                "Groups with global view permissions: {groupList}",
                &[("groupList", group_list(&view_all_groups_map))],
            ));
        }
        if !edit_all_groups_map.is_empty() {
            editor_groups_field.borrow_mut().base_mut().description = Some(e.t(
                &format!("{SITE_TREE}.EDITOR_GROUPS_FIELD_DESC"),
                "Groups with global edit permissions: {groupList}",
                &[("groupList", group_list(&edit_all_groups_map))],
            ));
        }
        let editors_options_source = to_source(&[
            ("LoggedInUsers", st("EDITANYONE", "Anyone who can log-in to the CMS")),
            (ONLY_THESE_USERS, st("EDITONLYTHESE", "Only these groups (choose from list)")),
            (ONLY_THESE_MEMBERS, t("EDITONLYTHESEMEMBERS", "Only these users (choose from list)")),
        ]);
        set_source(&editors_options_field, editors_options_source.clone());
        set_source(&top_level_options_field, editors_options_source);

        if !self.controller.st.member.as_deref().is_some_and(|m| m.check(&["EDIT_SITECONFIG"])) {
            fields.make_field_readonly(&["Tagline", "Title"]);
            // Hide and remove appropriate viewer, editor and top-level creator fields
            for (option, groups, members) in [
                ("CanViewType", "ViewerGroups", "ViewerMembers"),
                ("CanEditType", "EditorGroups", "EditorMembers"),
                ("CanCreateTopLevelType", "CreateTopLevelGroups", "CreateTopLevelMembers"),
            ] {
                fields.make_field_readonly(&[option]);
                match self.obj.get_str(option).as_str() {
                    ONLY_THESE_USERS => {
                        fields.make_field_readonly(&[groups]);
                        fields.remove_by_name(members, false);
                    }
                    ONLY_THESE_MEMBERS => {
                        fields.make_field_readonly(&[members]);
                        fields.remove_by_name(groups, false);
                    }
                    _ => {
                        fields.remove_by_name(groups, false);
                        fields.remove_by_name(members, false);
                    }
                }
            }
        }

        tab_main.borrow_mut().set_title(PhpValue::Str(t("TABMAIN", "Main")));
        tab_access.borrow_mut().set_title(PhpValue::Str(t("TABACCESS", "Access")));
        fields
    }
}

/// OptionsetField::setSource()
fn set_source(field: &FieldRc, source: PhpValue) {
    if let Some(f) = field.borrow_mut().downcast_mut::<OptionsetField>() {
        f.single_select_field.select_field.set_source(source);
    }
}

impl EditFormRecord for SiteConfigRecord {
    fn id(&self) -> i64 {
        self.obj.id()
    }
    /// SiteConfig::canView()
    fn can_view(&self) -> bool {
        self.site_config().can_view(self.controller.st.member.as_deref())
    }
    /// SiteConfig::canEdit()
    fn can_edit(&self) -> bool {
        self.site_config().can_edit(self.controller.st.member.as_deref())
    }
    /// SiteConfig::canDelete()
    fn can_delete(&self) -> bool {
        self.site_config().can_delete(self.controller.st.member.as_deref())
    }
    fn get_cms_fields(&self, r: &Renderer) -> FieldList {
        SiteConfigRecord::get_cms_fields(self, r.engine)
    }
    fn get_cms_actions(&self, _r: &Renderer) -> FieldList {
        FieldList::new(vec![])
    }
    /// Form::loadDataFrom($record): the fields and the many_many relations as lists of IDs
    fn load_data(&self) -> PhpValue {
        let rec = self.obj.record();
        let mut data: Vec<(&str, PhpValue)> = rec.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
        for name in MANY_MANY {
            let ids = relation_ids(&self.controller.st.store, self.obj.id(), name);
            data.push((name, PhpValue::list(ids.into_iter().map(PhpValue::Int).collect())));
        }
        PhpValue::assoc(data)
    }
}
