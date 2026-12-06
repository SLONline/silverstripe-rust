//! `SilverStripe\Dev\SapphireTest` – the test case of SilverStripe: the test states around every test
//! and test class, the temporary database with the class's fixtures, logging in, the test mailer and
//! the SilverStripe assertions.
//!
//! A PHP test class's static configuration (`$fixture_file`, `$illegal_extensions`, …) is a
//! `TestClass`; a test (the instance PHPUnit creates for one test method) is a `SapphireTest` holding
//! the database connection. `SapphireTest::$state` and `$tempDB` are statics of the thread. The
//! assertions return the PHPUnit failure message as an error.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use ::config::value::ConfigValue;

use super::state::fixture_test_state::FixtureTestState;
use super::state::sapphire_test_state::SapphireTestState;
use super::state::test_state::TestState;
use super::test_mailer::{SentEmail, TestMailer};
use crate::core::config::config::Config;
use crate::orm::connect::temp_database::TempDatabase;
use crate::orm::data_list::DataList;
use crate::orm::data_object::DataObject;
use crate::orm::has_many_list::HasManyList;
use crate::orm::many_many_list::ManyManyList;
use crate::orm::DataStore;
use crate::php_serialize::PhpValue;
use crate::security::Member;
use super::constraint::{FieldAccess, Match};

/// The PHP class name
pub const CLASS: &str = "SilverStripe\\Dev\\SapphireTest";

/// the extensions of a class in `$illegal_extensions`: `'*'` or a list
#[derive(Clone, Debug)]
pub enum Extensions {
    /// `'*'`: every extension
    All,
    /// the listed extensions
    List(Vec<String>),
}

/// The static configuration of a test class
#[derive(Clone, Debug, Default)]
pub struct TestClass {
    /// static::class
    pub name: String,
    /// the folder of the test class's file (ClassLoader::getItemPath())
    pub path: PathBuf,
    /// $fixture_file (a string or a list)
    pub fixture_files: Vec<String>,
    /// $illegal_extensions
    pub illegal_extensions: Vec<(String, Extensions)>,
    /// $required_extensions
    pub required_extensions: Vec<(String, Vec<String>)>,
    /// $extra_dataobjects
    pub extra_dataobjects: Vec<String>,
    /// $extra_controllers
    pub extra_controllers: Vec<String>,
}

impl TestClass {
    /// A test class named `name` whose file is in `path`, without configuration
    pub fn new(name: &str, path: impl Into<PathBuf>) -> TestClass {
        TestClass { name: name.to_string(), path: path.into(), ..Default::default() }
    }
}

thread_local! {
    /// SapphireTest::$state
    static STATE: RefCell<Option<SapphireTestState>> = const { RefCell::new(None) };
    /// SapphireTest::$tempDB
    static TEMP_DB: RefCell<Option<TempDatabase>> = const { RefCell::new(None) };
    /// SapphireTest::$is_running_test
    static IS_RUNNING_TEST: Cell<bool> = const { Cell::new(false) };
}

/// `SapphireTest`: one test (the instance PHPUnit creates for a test method)
pub struct SapphireTest {
    /// the static configuration of the test class
    pub class: Rc<TestClass>,
    /// the database connection (DB::get_conn()); its viewer is the logged in member
    pub ds: DataStore,
    /// $usesDatabase
    pub uses_database: Option<bool>,
    /// $usesTransactions
    pub uses_transactions: bool,
    /// $requireDefaultRecordsFrom
    pub require_default_records_from: Vec<String>,
    /// $doSetSupportedModuleLocaleToUS
    pub do_set_supported_module_locale_to_us: bool,
    /// the annotations of the test method (getAnnotations()['method']): `@useDatabase false` …
    pub method_annotations: Vec<(String, Vec<String>)>,
    /// the annotations of the test class (getAnnotations()['class'])
    pub class_annotations: Vec<(String, Vec<String>)>,
    /// onBeforeLoadFixtures() of the test class
    pub before_load_fixtures: Option<Box<dyn FnMut(&DataStore)>>,
    /// $cache_generatedMembers: permission code => member ID
    cache_generated_members: Vec<(String, i64)>,
    /// $origMaxExecutionTime
    orig_max_execution_time: i64,
}

impl SapphireTest {
    /// A test of `class` on the database connection `ds`
    pub fn new(class: Rc<TestClass>, ds: DataStore) -> SapphireTest {
        SapphireTest {
            class,
            ds,
            uses_database: None,
            uses_transactions: true,
            require_default_records_from: vec![],
            do_set_supported_module_locale_to_us: true,
            method_annotations: vec![],
            class_annotations: vec![],
            before_load_fixtures: None,
            cache_generated_members: vec![],
            orig_max_execution_time: 0,
        }
    }

    /// tempDB(): `f` with the temporary database holder (created on first use)
    pub fn with_temp_db<R>(f: impl FnOnce(&mut TempDatabase) -> R) -> R {
        TEMP_DB.with(|t| f(t.borrow_mut().get_or_insert_with(TempDatabase::new)))
    }

    /// `static::$state`: `f` with the registered state (None before start())
    pub fn with_state<R>(f: impl FnOnce(Option<&mut SapphireTestState>) -> R) -> R {
        STATE.with(|s| f(s.borrow_mut().as_mut()))
    }

    /// getIllegalExtensions()
    pub fn get_illegal_extensions(&self) -> &[(String, Extensions)] {
        &self.class.illegal_extensions
    }

    /// getRequiredExtensions()
    pub fn get_required_extensions(&self) -> &[(String, Vec<String>)] {
        &self.class.required_extensions
    }

    /// is_running_test()
    pub fn is_running_test() -> bool {
        IS_RUNNING_TEST.with(|r| r.get())
    }

    /// set_is_running_test($bool) (MetaData::$isRunningUnitTests: the local repositories.json is read)
    pub fn set_is_running_test(running: bool) {
        IS_RUNNING_TEST.with(|r| r.set(running));
    }

    /// get_fixture_file()
    pub fn get_fixture_file(&self) -> &[String] {
        &self.class.fixture_files
    }

    /// getUsesDatabase()
    pub fn get_uses_database(&self) -> Option<bool> {
        self.uses_database
    }

    /// getUsesTransactions()
    pub fn get_uses_transactions(&self) -> bool {
        self.uses_transactions
    }

    /// getRequireDefaultRecordsFrom()
    pub fn get_require_default_records_from(&self) -> &[String] {
        &self.require_default_records_from
    }

    /// onBeforeLoadFixtures(): no-op unless the test class gives one
    pub fn on_before_load_fixtures(&mut self) {
        if let Some(f) = self.before_load_fixtures.as_mut() {
            f(&self.ds);
        }
    }

    /// setUp()
    pub fn set_up(&mut self) {
        // Call state helpers
        let state = STATE.with(|s| s.borrow_mut().take());
        let mut state = state.expect("SapphireTest failed to bootstrap!");
        state.set_up(self);
        STATE.with(|s| *s.borrow_mut() = Some(state));
        self.set_i18n_locale();

        // Set default timezone consistently to avoid NZ-specific dependencies: the Rust code uses UTC

        // Member::set_password_validator(null)
        crate::security::member::set_password_validator(false);
        Config::for_class("SilverStripe\\Control\\Cookie").set("report_errors", ConfigValue::Bool(false));
        // RootURLController::reset() and Security::clear_database_is_ready(): the Rust controllers keep
        // no cached state between requests

        // Set up test routes
        self.set_up_routes();

        let fixture_files = self.get_fixture_paths();
        if self.should_setup_database_for_current_test(&fixture_files) {
            self.log_in_with_permission(&["ADMIN"]);
        }

        // turn off template debugging
        Config::for_class("SilverStripe\\View\\SSViewer").set("source_file_comments", ConfigValue::Bool(false));

        // Set up the test mailer and register it as a service
        TestMailer::register(Some(TestMailer::new()));

        let email = Config::for_class("SilverStripe\\Control\\Email\\Email");
        email.remove("send_all_emails_to");
        email.remove("send_all_emails_from");
        email.remove("cc_all_emails_to");
        email.remove("bcc_all_emails_to");

        self.orig_max_execution_time = crate::core::environment::Environment::ini_max_execution_time();
    }

    /// The `@useDatabase` annotation of the test method
    pub fn use_database_annotation(&self) -> Option<&str> {
        self.method_annotations.iter().find(|(k, _)| k == "useDatabase").and_then(|(_, v)| v.first()).map(String::as_str)
    }

    /// shouldSetupDatabaseForCurrentTest($fixtureFiles)
    fn should_setup_database_for_current_test(&self, fixture_files: &[String]) -> bool {
        let database_enabled_by_default = !fixture_files.is_empty() || self.uses_database == Some(true);
        (database_enabled_by_default && !self.current_test_disables_database()) || self.current_test_enables_database()
    }

    /// currentTestEnablesDatabase()
    fn current_test_enables_database(&self) -> bool {
        self.use_database_annotation().is_some_and(|v| v != "false")
    }

    /// currentTestDisablesDatabase()
    fn current_test_disables_database(&self) -> bool {
        self.use_database_annotation() == Some("false")
    }

    /// setUpBeforeClass()
    pub fn set_up_before_class(class: &TestClass, ds: &DataStore) {
        // Disallow the use of DB replicas in tests: the Rust application has one connection

        // Start tests
        Self::start();
        // Call state helpers
        let state = STATE.with(|s| s.borrow_mut().take());
        let mut state = state.expect("SapphireTest failed to bootstrap!");
        state.set_up_once(class, ds);
        STATE.with(|s| *s.borrow_mut() = Some(state));

        // Build DB if we have objects
        if !class.extra_dataobjects.is_empty() {
            Self::reset_db_schema(class, ds, true, true);
        }
    }

    /// tearDownAfterClass()
    pub fn tear_down_after_class(class: &TestClass, ds: &DataStore) {
        // Call state helpers
        let state = STATE.with(|s| s.borrow_mut().take());
        if let Some(mut state) = state {
            state.tear_down_once(class, ds);
            STATE.with(|s| *s.borrow_mut() = Some(state));
        }
        // Reset DB schema
        Self::reset_db_schema(class, ds, false, false);
    }

    fn with_fixture_state<R>(&self, f: impl FnOnce(&mut FixtureTestState) -> R) -> R {
        STATE.with(|s| {
            let mut s = s.borrow_mut();
            let state = s.as_mut().and_then(|s| s.state::<FixtureTestState>("fixtures")).expect("no fixtures state");
            f(state)
        })
    }

    /// idFromFixture($className, $identifier)
    pub fn id_from_fixture(&self, class_name: &str, identifier: &str) -> Result<i64, String> {
        let id = self.with_fixture_state(|s| s.get_fixture_factory(&self.class.name).and_then(|f| f.get_id(class_name, identifier)));
        match id {
            Some(id) if id != 0 => Ok(id),
            _ => Err(format!("Couldn't find object '{identifier}' (class: {class_name})")),
        }
    }

    /// allFixtureIDs($className): identifier => ID
    pub fn all_fixture_ids(&self, class_name: &str) -> Vec<(String, i64)> {
        self.with_fixture_state(|s| s.get_fixture_factory(&self.class.name).and_then(|f| f.get_ids(class_name).cloned()).unwrap_or_default())
    }

    /// objFromFixture($className, $identifier)
    pub fn obj_from_fixture(&self, class_name: &str, identifier: &str) -> Result<DataObject, String> {
        let obj = self.with_fixture_state(|s| s.get_fixture_factory(&self.class.name).map(|f| f.get(&self.ds, class_name, identifier)));
        match obj {
            Some(Ok(Some(obj))) => Ok(obj),
            Some(Err(e)) => Err(e.to_string()),
            _ => Err(format!("Couldn't find object '{identifier}' (class: {class_name})")),
        }
    }

    /// clearFixtures()
    pub fn clear_fixtures(&self) {
        self.with_fixture_state(|s| {
            if let Some(f) = s.get_fixture_factory(&self.class.name) {
                let _ = f.clear(&self.ds, None, false);
            }
        });
    }

    /// getCurrentAbsolutePath()
    pub fn get_current_absolute_path(&self) -> &Path {
        &self.class.path
    }

    /// getCurrentRelativePath()
    pub fn get_current_relative_path(&self) -> String {
        let base = crate::control::director::Director::base_folder();
        let path = self.get_current_absolute_path().to_string_lossy().into_owned();
        match path.strip_prefix(&base) {
            Some(rest) => rest.trim_start_matches('/').to_string(),
            None => path,
        }
    }

    /// tearDown()
    pub fn tear_down(&mut self) {
        // Reset mocked datetime
        crate::orm::clear_mock_now();

        // Stop the redirection that might have been requested in the test: the Rust controllers are
        // created for each request

        // Call state helpers
        let state = STATE.with(|s| s.borrow_mut().take());
        if let Some(mut state) = state {
            state.tear_down(self);
            STATE.with(|s| *s.borrow_mut() = Some(state));
        }
        // Reset max_execution_time: the Rust application has no time limit
    }

    /// clearEmails()
    pub fn clear_emails(&self) -> bool {
        TestMailer::with_registered(|m| match m {
            Some(m) => {
                m.clear_emails();
                true
            }
            None => false,
        })
    }

    /// findEmail($to, $from, $subject, $content)
    pub fn find_email(to: &str, from: Option<&str>, subject: Option<&str>, content: Option<&str>) -> Option<SentEmail> {
        TestMailer::with_registered(|m| m.and_then(|m| m.find_email(to, from, subject, content).cloned()))
    }

    /// assertEmailSent($to, $from, $subject, $content)
    pub fn assert_email_sent(to: &str, from: Option<&str>, subject: Option<&str>, content: Option<&str>) -> Result<(), String> {
        let found = Self::find_email(to, from, subject, content).is_some();
        let mut info_parts = String::new();
        let mut with_parts = vec![];
        if !to.is_empty() {
            info_parts += &format!(" to '{to}'");
        }
        if let Some(from) = from.filter(|f| !f.is_empty()) {
            info_parts += &format!(" from '{from}'");
        }
        if let Some(subject) = subject.filter(|s| !s.is_empty()) {
            with_parts.push(format!("subject '{subject}'"));
        }
        if let Some(content) = content.filter(|c| !c.is_empty()) {
            with_parts.push(format!("content '{content}'"));
        }
        if !with_parts.is_empty() {
            info_parts += &format!(" with {}", with_parts.join(" and "));
        }
        assert_true(found, &format!("Failed asserting that an email was sent{info_parts}."))
    }

    /// assertListContains($matches, $list, $message); `list_export` is the export of the list
    pub fn assert_list_contains<T: FieldAccess>(matches: Vec<Match>, list: &[T], list_export: &str, message: &str) -> Result<(), String> {
        super::constraint::ss_list_contains::SSListContains::new(matches).evaluate(list, list_export, message)
    }

    /// assertListNotContains($matches, $list, $message): LogicalNot(SSListContains)
    pub fn assert_list_not_contains<T: FieldAccess>(matches: Vec<Match>, list: &[T], list_export: &str, message: &str) -> Result<(), String> {
        let mut constraint = super::constraint::ss_list_contains::SSListContains::new(matches);
        if !constraint.matches(list) {
            return Ok(());
        }
        // LogicalNot::negate(): "contains " becomes "does not contain "
        let negated = constraint.to_string().replace("contains ", "does not contain ");
        Err(super::constraint::failure_message(list_export, &negated, message))
    }

    /// assertListEquals($matches, $list, $message)
    pub fn assert_list_equals<T: FieldAccess>(matches: Vec<Match>, list: &[T], list_export: &str, message: &str) -> Result<(), String> {
        super::constraint::ss_list_contains_only::SSListContainsOnly::new(matches).evaluate(list, list_export, message)
    }

    /// assertListAllMatch($match, $list, $message)
    pub fn assert_list_all_match<T: FieldAccess>(r#match: Match, list: &[T], list_export: &str, message: &str) -> Result<(), String> {
        super::constraint::ss_list_contains_only_matching_items::SSListContainsOnlyMatchingItems::new(r#match).evaluate(list, list_export, message)
    }

    /// normaliseSQL($sql)
    pub fn normalise_sql(sql: &str) -> String {
        static WS: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| regex::Regex::new(r"\s+").unwrap());
        WS.replace_all(sql, " ").trim().to_string()
    }

    /// assertSQLEquals($expectedSQL, $actualSQL, $message)
    pub fn assert_sql_equals(expected_sql: &str, actual_sql: &str, message: &str) -> Result<(), String> {
        let expected = Self::normalise_sql(expected_sql);
        let actual = Self::normalise_sql(actual_sql);
        if expected == actual {
            return Ok(());
        }
        Err(with_description(message, &format!("Failed asserting that two strings are equal.\n--- Expected\n+++ Actual\n@@ @@\n-'{expected}'\n+'{actual}'")))
    }

    /// assertSQLContains($needleSQL, $haystackSQL, $message)
    pub fn assert_sql_contains(needle_sql: &str, haystack_sql: &str, message: &str) -> Result<(), String> {
        let needle = Self::normalise_sql(needle_sql);
        let haystack = Self::normalise_sql(haystack_sql);
        if haystack.contains(&needle) {
            return Ok(());
        }
        Err(with_description(message, &format!("Failed asserting that '{haystack}' contains \"{needle}\".")))
    }

    /// assertSQLNotContains($needleSQL, $haystackSQL, $message)
    pub fn assert_sql_not_contains(needle_sql: &str, haystack_sql: &str, message: &str) -> Result<(), String> {
        let needle = Self::normalise_sql(needle_sql);
        let haystack = Self::normalise_sql(haystack_sql);
        if !haystack.contains(&needle) {
            return Ok(());
        }
        Err(with_description(message, &format!("Failed asserting that '{haystack}' does not contain \"{needle}\".")))
    }

    /// start(): the test state registered (the TestKernel is booted by the test binary itself, which
    /// has the manifests and the database)
    pub fn start() {
        if Self::is_running_test() {
            return;
        }
        Self::set_is_running_test(true);
        // Register state
        STATE.with(|s| {
            let mut s = s.borrow_mut();
            if s.is_none() {
                *s = Some(SapphireTestState::with_default_states());
            }
        });
        // Register temp DB holder
        Self::with_temp_db(|_| ());
    }

    /// resetDBSchema($includeExtraDataObjects, $forceCreate)
    pub fn reset_db_schema(class: &TestClass, ds: &DataStore, include_extra_data_objects: bool, force_create: bool) {
        let exists = TEMP_DB.with(|t| t.borrow().is_some());
        if !exists {
            return;
        }
        Self::with_temp_db(|t| {
            // Check if DB is active before reset
            if !t.is_used(ds) {
                if !force_create {
                    return;
                }
                t.build(ds);
            }
            let extra = if include_extra_data_objects { class.extra_dataobjects.clone() } else { vec![] };
            t.reset_db_schema(ds, &extra);
        });
    }

    /// actWithPermission($permCode, $callback): Member::actAs() (the viewer of the connection)
    pub fn act_with_permission<R>(&mut self, perm_code: &[&str], callback: impl FnOnce(&DataStore) -> R) -> Result<R, String> {
        let member = self.create_member_with_permission(perm_code)?;
        let previous = self.ds.viewer.replace(Rc::new(member));
        let r = callback(&self.ds);
        self.ds.viewer = previous;
        Ok(r)
    }

    /// createMemberWithPermission($permCode): a member in the group `$permCode group` with the
    /// permissions (cached by the joined code)
    pub fn create_member_with_permission(&mut self, perm_array: &[&str]) -> Result<Member, String> {
        let perm_code = perm_array.join(".");
        let ds = &self.ds;
        // Check cached member
        if let Some((_, id)) = self.cache_generated_members.iter().find(|(c, _)| *c == perm_code) {
            return Member::load(ds, *id).ok_or_else(|| format!("Member #{id} not found"));
        }
        let e = |e: crate::orm::data_object::OrmError| e.to_string();
        // Generate group with these permissions
        let group = DataList::create(crate::security::group::CLASS)
            .filter_any_by(&[("Code", PhpValue::Str(format!("{perm_code}-group"))), ("Title", PhpValue::Str(format!("{perm_code} group")))])?
            .first(ds)
            .map_err(e)?;
        let mut group = match group.filter(|g| g.exists()) {
            Some(g) => g,
            None => {
                let mut g = DataObject::create(ds, crate::security::group::CLASS);
                g.set_field("Title", PhpValue::Str(format!("{perm_code} group")));
                g.write(ds).map_err(e)?;
                g
            }
        };

        // Create each individual permission
        for perm_array_item in perm_array {
            let mut permission = DataObject::create(ds, crate::security::permission::CLASS);
            permission.set_field("Code", PhpValue::str(*perm_array_item));
            permission.write(ds).map_err(e)?;
            if let Some(list) = HasManyList::for_relation(&group, "Permissions") {
                list.add(ds, &mut permission).map_err(e)?;
            }
        }

        let member = DataList::create(crate::security::member::CLASS).filter("Email", PhpValue::Str(format!("{perm_code}@example.org"))).first(ds).map_err(e)?;
        let mut member = member.unwrap_or_else(|| DataObject::create(ds, crate::security::member::CLASS));
        member.set_field("FirstName", PhpValue::Str(perm_code.clone()));
        member.set_field("Surname", PhpValue::str("User"));
        member.set_field("Email", PhpValue::Str(format!("{perm_code}@example.org")));
        member.write(ds).map_err(e)?;
        if let Some(list) = ManyManyList::for_relation(&group, "Members") {
            list.add(ds, member.id()).map_err(e)?;
        }
        group.write(ds).map_err(e)?;
        self.cache_generated_members.push((perm_code, member.id()));
        Member::load(ds, member.id()).ok_or_else(|| format!("Member #{} not found", member.id()))
    }

    /// logInWithPermission($permCode = 'ADMIN'): the member's ID
    pub fn log_in_with_permission(&mut self, perm_code: &[&str]) -> i64 {
        match self.create_member_with_permission(perm_code) {
            Ok(member) => {
                let id = member.id();
                self.log_in_as_member(member);
                id
            }
            Err(e) => panic!("{e}"),
        }
    }

    /// logInAs($member) with a member ID
    pub fn log_in_as_id(&mut self, id: i64) {
        if let Some(member) = Member::load(&self.ds, id) {
            self.log_in_as_member(member);
        }
    }

    /// logInAs($member) with a fixture identifier
    pub fn log_in_as(&mut self, identifier: &str) -> Result<(), String> {
        let obj = self.obj_from_fixture(crate::security::member::CLASS, identifier)?;
        self.log_in_as_id(obj.id());
        Ok(())
    }

    /// logInAs(Member $member): IdentityStore::logIn() makes it the current user
    pub fn log_in_as_member(&mut self, member: Member) {
        self.ds.viewer = Some(Rc::new(member));
    }

    /// logOut()
    pub fn log_out(&mut self) {
        self.ds.viewer = None;
    }

    /// useTestTheme($themeBaseDir, $theme, $callback)
    pub fn use_test_theme<R>(theme_base_dir: &str, theme: &str, callback: impl FnOnce() -> R) -> R {
        Config::nest();
        let base = crate::control::director::Director::base_folder();
        let theme_base_dir = theme_base_dir.strip_prefix(base.as_str()).unwrap_or(theme_base_dir);
        let ssviewer = Config::for_class("SilverStripe\\View\\SSViewer");
        ssviewer.set("theme_enabled", ConfigValue::Bool(true));
        // SSViewer::set_themes([...]) (the `themes` config SSViewer::get_themes() falls back to)
        let mut themes = ::config::value::PhpArray::new();
        themes.push(ConfigValue::Str(format!("{theme_base_dir}/themes/{theme}")));
        themes.push(ConfigValue::Str("$default".into()));
        ssviewer.set("themes", ConfigValue::Array(themes));
        let r = callback();
        Config::unnest();
        r
    }

    /// getFixturePaths()
    pub fn get_fixture_paths(&self) -> Vec<String> {
        self.class.fixture_files.iter().map(|f| self.resolve_fixture_path(f)).collect()
    }

    /// getExtraDataObjects()
    pub fn get_extra_data_objects(&self) -> &[String] {
        &self.class.extra_dataobjects
    }

    /// getExtraControllers()
    pub fn get_extra_controllers(&self) -> &[String] {
        &self.class.extra_controllers
    }

    /// resolveFixturePath($fixtureFilePath)
    fn resolve_fixture_path(&self, fixture_file_path: &str) -> String {
        // support loading via composer name path.
        if fixture_file_path.contains(':') {
            return crate::manifest::module_resource_loader::ModuleResourceLoader.resolve_path(fixture_file_path).ok().flatten().unwrap_or_else(|| fixture_file_path.to_string());
        }
        // Support fixture paths relative to the test class, rather than relative to webroot
        if let Ok(p) = self.get_current_absolute_path().join(fixture_file_path).canonicalize() {
            return p.to_string_lossy().into_owned();
        }
        // Check if file exists relative to base dir
        if let Ok(p) = PathBuf::from(format!("{}/{fixture_file_path}", crate::control::director::Director::base_folder())).canonicalize() {
            return p.to_string_lossy().into_owned();
        }
        fixture_file_path.to_string()
    }

    /// setUpRoutes()
    fn set_up_routes(&self) {
        // Get overridden routes
        let mut rules = self.get_extra_routes();
        // Add all other routes
        if let Some(ConfigValue::Array(existing)) = Config::for_class("SilverStripe\\Control\\Director").uninherited("rules") {
            for (route, rule) in existing.iter() {
                let route = match route { ::config::value::Key::Int(i) => i.to_string(), ::config::value::Key::Str(s) => s.clone() };
                if !rules.iter().any(|(r, _)| *r == route) {
                    rules.push((route, rule.clone()));
                }
            }
        }
        // Add default catch-all rule
        let catch_all = "$Controller//$Action/$ID/$OtherID".to_string();
        rules.retain(|(r, _)| *r != catch_all);
        rules.push((catch_all, ConfigValue::Str("*".into())));
        // Add controller-name auto-routing
        let mut arr = ::config::value::PhpArray::new();
        for (route, rule) in rules {
            arr.insert(::config::value::Key::Str(route), rule);
        }
        Config::for_class("SilverStripe\\Control\\Director").set("rules", ConfigValue::Array(arr));
    }

    /// getExtraRoutes(): `<Link() of the controller>//$Action/$ID/$OtherID` => class
    fn get_extra_routes(&self) -> Vec<(String, ConfigValue)> {
        let mut rules = vec![];
        for class in self.get_extra_controllers() {
            // Controller::singleton($class)->Link(): the configured url_segment
            let segment = Config::for_class(class).get("url_segment", ::config::collections::config_collection_interface::Exclude::NONE).map(|v| v.to_php_string()).unwrap_or_default();
            let link = crate::control::director::Director::make_relative(&segment);
            let route = format!("{}//$Action/$ID/$OtherID", link.trim_end_matches('/'));
            rules.push((route, ConfigValue::Str(class.clone())));
        }
        rules
    }

    /// createInvalidArgumentException($argument, $type, $value): the message of the exception
    pub fn create_invalid_argument_exception(argument: i64, ty: &str, value: Option<&PhpValue>, class: &str, function: &str) -> String {
        let value = match value {
            Some(v) => format!(" ({}#{}) ", php_gettype(v), v.to_php_string()),
            None => " (No Value) ".to_string(),
        };
        format!("Argument #{argument}{value}of {class}::{function}() must be a {ty}")
    }

    /// getAnnotations(): `['method' => …, 'class' => …]`
    pub fn get_annotations(&self) -> [(&'static str, &[(String, Vec<String>)]); 2] {
        [("method", &self.method_annotations), ("class", &self.class_annotations)]
    }

    /// Annotations parsed from a doc comment (`@key value` lines)
    pub fn parse_annotations(doc_comment: &str) -> Vec<(String, Vec<String>)> {
        static RE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| regex::Regex::new(r"(?s)@(.*?)\n").unwrap());
        let mut ret: Vec<(String, Vec<String>)> = vec![];
        for c in RE.captures_iter(doc_comment) {
            let mut parts = c[1].split(' ');
            let key = parts.next().unwrap_or("").to_string();
            let value = parts.collect::<Vec<_>>().join(" ");
            match ret.iter_mut().find(|(k, _)| *k == key) {
                Some((_, v)) => v.push(value),
                None => ret.push((key, vec![value])),
            }
        }
        ret
    }

    /// mockSleep($seconds): now() moved on by the seconds
    pub fn mock_sleep(seconds: i64) -> String {
        let now = chrono::NaiveDateTime::parse_from_str(&crate::orm::db_now(), "%Y-%m-%d %H:%M:%S").unwrap_or_default() + chrono::Duration::seconds(seconds);
        let now = now.format("%Y-%m-%d %H:%M:%S").to_string();
        crate::orm::set_mock_now(&now);
        now
    }

    /// setI18nLocale(): en_US for the modules of silverstripe/supported-modules, else the default
    fn set_i18n_locale(&self) {
        if !self.do_set_supported_module_locale_to_us {
            Self::set_locale_to_default();
            return;
        }
        let path = self.get_current_relative_path();
        static VENDOR: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| regex::Regex::new(r"(^|/)vendor/([^/]+/[^/]+)/.+").unwrap());
        let base = crate::control::director::Director::base_folder();
        let packagist_name = match VENDOR.captures(&path) {
            // Running unit tests of a module in the vendor folder
            Some(c) => c[2].to_string(),
            // Running unit tests of a module or project in the root folder
            None => std::fs::read_to_string(format!("{base}/composer.json"))
                .ok()
                .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
                .and_then(|j| j.get("name").and_then(|n| n.as_str()).map(String::from))
                .unwrap_or_default(),
        };
        // MetaData::getMetaDataByPackagistName() (the local repositories.json while running tests)
        assert!(packagist_name.contains('/'), "$packagistName must be a valid org/repo reference.");
        let is_supported_module = std::fs::read_to_string(format!("{base}/vendor/silverstripe/supported-modules/repositories.json"))
            .ok()
            .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
            .and_then(|j| j.as_object().cloned())
            .is_some_and(|categories| categories.values().filter_map(|c| c.as_array()).flatten().any(|r| r.get("packagist").and_then(|p| p.as_str()) == Some(packagist_name.as_str())));
        if is_supported_module {
            // Anything that is in silverstripe/supported-module has unit tests in en_US
            Config::for_class("SilverStripe\\i18n\\i18n").set("default_locale", ConfigValue::Str("en_US".into()));
            crate::i18n::i18n::I18n::set_locale("en_US");
        } else {
            Self::set_locale_to_default();
        }
    }

    /// setLocaleToDefault()
    fn set_locale_to_default() {
        let default = Config::for_class("SilverStripe\\i18n\\i18n").get("default_locale", ::config::collections::config_collection_interface::Exclude::NONE).map(|v| v.to_php_string()).unwrap_or_default();
        crate::i18n::i18n::I18n::set_locale(&default);
    }
}

/// gettype($value)
fn php_gettype(v: &PhpValue) -> &'static str {
    match v {
        PhpValue::Null => "NULL",
        PhpValue::Bool(_) => "boolean",
        PhpValue::Int(_) => "integer",
        PhpValue::Float(_) => "double",
        PhpValue::Str(_) => "string",
        PhpValue::Array(_) => "array",
        PhpValue::Object(..) => "object",
    }
}

/// the PHPUnit failure: the message first, then the description
fn with_description(message: &str, failure: &str) -> String {
    if message.is_empty() {
        failure.to_string()
    } else {
        format!("{message}\n{failure}")
    }
}

/// assertTrue($condition, $message)
fn assert_true(condition: bool, message: &str) -> Result<(), String> {
    if condition {
        Ok(())
    } else {
        Err(with_description(message, "Failed asserting that false is true."))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::orm::connect::my_sql_schema_manager::MySQLSchemaManager;

    #[test]
    fn helpers() {
        assert_eq!(SapphireTest::normalise_sql("SELECT  *\n FROM\t\"A\"  "), "SELECT * FROM \"A\"");
        assert!(SapphireTest::assert_sql_contains("FROM  \"A\"", "SELECT * FROM \"A\" WHERE 1", "").is_ok());
        let ann = SapphireTest::parse_annotations("/**\n * @useDatabase false\n * @group a b\n */");
        assert_eq!(ann, vec![("useDatabase".to_string(), vec!["false".to_string()]), ("group".to_string(), vec!["a b".to_string()])]);
        assert_eq!(SapphireTest::create_invalid_argument_exception(1, "array", None, "C", "f"), "Argument #1 (No Value) of C::f() must be a array");
    }

    /// Two tests of a class with a fixture on a temporary database, as PHPUnit runs
    /// scratch/sapphire/SapphireLifecycleTest.php (SAPPHIRE_DIR: its folder)
    #[test]
    #[ignore]
    fn lifecycle() {
        let Ok(dir) = std::env::var("SAPPHIRE_DIR") else { return };
        let _lock = Config::test_lock();
        let cfg = crate::orm::DbConfig { host: "127.0.0.1".into(), port: 3306, user: "root".into(), pass: "root".into(), name: "ss_rust_wt5".into() };
        let pool = crate::orm::pool(&cfg, 2);
        let new_ds = || DataStore::new(pool.get_conn().unwrap(), PathBuf::from("."));
        let mut class = TestClass::new("SapphireLifecycleTest", &dir);
        class.fixture_files = vec!["SapphireLifecycleTest.yml".into()];
        let class = Rc::new(class);

        let dump = |t: &SapphireTest, label: &str| {
            let map = |c: &str, f: &str| -> String {
                let rows = DataList::create(c).sort("ID", "ASC").to_vec(&t.ds).unwrap();
                format!("{{{}}}", rows.iter().map(|o| format!("\"{}\":\"{}\"", o.id(), o.get_field(f).to_php_string())).collect::<Vec<_>>().join(","))
            };
            let user = t.ds.viewer.as_ref().map(|m| format!("{}/{}", m.email.clone().unwrap_or_default(), m.name())).unwrap_or("-".into());
            println!("{label} groups={} members={} perms={} user={user}", map("SilverStripe\\Security\\Group", "Title"), map("SilverStripe\\Security\\Member", "Email"), map("SilverStripe\\Security\\Permission", "Code"));
            let pairs = |sql: &str| -> String {
                let (rows, _) = t.ds.query(sql).unwrap();
                format!("{{{}}}", rows.iter().map(|r| format!("\"{}\":{}", r[0].1.to_php_string(), r[1].1.to_php_string())).collect::<Vec<_>>().join(","))
            };
            println!("{label} groupmembers={} groupperms={}", pairs("SELECT \"GroupID\",\"MemberID\" FROM \"Group_Members\" ORDER BY \"GroupID\",\"MemberID\""), pairs("SELECT \"ID\",\"GroupID\" FROM \"Permission\" ORDER BY \"ID\""));
        };

        // one connection, as PHP's DB::get_conn()
        let ds = new_ds();
        SapphireTest::set_up_before_class(&class, &ds);

        // testFirst
        let mut t = SapphireTest::new(class.clone(), ds);
        t.set_up();
        let all = t.all_fixture_ids("SilverStripe\\Security\\Member");
        println!("g1={} m1={} all={{{}}}", t.id_from_fixture("SilverStripe\\Security\\Group", "g1").unwrap(), t.obj_from_fixture("SilverStripe\\Security\\Member", "m1").unwrap().get_field("FirstName").to_php_string(), all.iter().map(|(k, v)| format!("\"{k}\":{v}")).collect::<Vec<_>>().join(","));
        dump(&t, "first");
        let mut g = DataObject::create(&t.ds, "SilverStripe\\Security\\Group");
        g.set_field("Title", PhpValue::str("Temp"));
        g.write(&t.ds).unwrap();
        let groups = DataList::create("SilverStripe\\Security\\Group").to_vec(&t.ds).unwrap();
        let m = |v: &str| vec![("Title".to_string(), PhpValue::str(v))];
        SapphireTest::assert_list_equals(vec![m("Fixture Group"), m("ADMIN group"), m("Temp")], &groups, "list", "").unwrap();
        println!("fail={}", SapphireTest::assert_list_contains(vec![m("Nope")], &groups, "LIST", "").unwrap_err().lines().next().unwrap());
        println!("mail={}", SapphireTest::assert_email_sent("a@b.c", None, None, None).unwrap_err());
        t.tear_down();
        let ds = t.ds;

        // testSecond
        let mut t = SapphireTest::new(class.clone(), ds);
        t.set_up();
        dump(&t, "second");
        t.log_in_with_permission(&["EDIT_X"]);
        dump(&t, "second2");
        t.tear_down();
        let class_ds = t.ds;

        SapphireTest::tear_down_after_class(&class, &class_ds);
        let name = MySQLSchemaManager::new(&class_ds).get_selected_database();
        println!("left on {name}");
        // the temporary database is dropped at the end of the run (teardown_on_exit)
        SapphireTest::with_temp_db(|t| t.kill(&class_ds));
    }
}
