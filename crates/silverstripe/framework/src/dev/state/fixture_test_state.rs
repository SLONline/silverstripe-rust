//! `SilverStripe\Dev\State\FixtureTestState` – the temporary database built and the test class's
//! fixtures loaded for a test that needs the database; each test runs in a transaction that is
//! rolled back (or the database is dropped)

use std::path::{Path, PathBuf};

use super::test_state::TestState;
use crate::dev::fixture_factory::FixtureFactory;
use crate::dev::sapphire_test::{SapphireTest, TestClass};
use crate::dev::yaml_fixture::YamlFixture;
use crate::orm::data_object::DataObject;
use crate::orm::DataStore;

/// The PHP class name
pub const CLASS: &str = "SilverStripe\\Dev\\State\\FixtureTestState";

#[derive(Default)]
/// `FixtureTestState`: the fixture factories of the test classes
pub struct FixtureTestState {
    fixture_factories: Vec<(String, FixtureFactory)>,
    loaded: Vec<(String, bool)>,
}

impl FixtureTestState {
    /// getFixtureFactory($class)
    pub fn get_fixture_factory(&mut self, class: &str) -> Option<&mut FixtureFactory> {
        let test_class = class.to_lowercase();
        self.fixture_factories.iter_mut().find(|(c, _)| *c == test_class).map(|(_, f)| f)
    }

    /// setFixtureFactory(FixtureFactory $factory, $class)
    pub fn set_fixture_factory(&mut self, factory: FixtureFactory, class: &str) {
        let class = class.to_lowercase();
        self.fixture_factories.retain(|(c, _)| *c != class);
        self.fixture_factories.push((class, factory));
    }

    /// getFixturePaths($fixtures, $test)
    fn get_fixture_paths(fixtures: &[String], test: &SapphireTest) -> Vec<String> {
        fixtures.iter().map(|f| Self::resolve_fixture_path(f, test)).collect()
    }

    /// loadFixtures($test)
    fn load_fixtures(&mut self, test: &SapphireTest) -> Result<(), String> {
        let paths = Self::get_fixture_paths(&test.class.fixture_files, test);
        for fixture_file in paths {
            self.load_fixture(&fixture_file, test)?;
        }
        // Flag as loaded
        self.set_loaded(&test.class.name, true);
        Ok(())
    }

    /// loadFixture($fixtureFile, $test)
    fn load_fixture(&mut self, fixture_file: &str, test: &SapphireTest) -> Result<(), String> {
        let fixture = YamlFixture::new(fixture_file, Path::new(&crate::control::director::Director::base_folder())).map_err(|e| e.to_string())?;
        let factory = self.get_fixture_factory(&test.class.name).ok_or("no fixture factory")?;
        fixture.write_into(&test.ds, factory).map_err(|e| e.to_string())
    }

    /// resolveFixturePath($fixtureFilePath, $test): relative to the test class, then to the base
    /// folder, else as given
    fn resolve_fixture_path(fixture_file_path: &str, test: &SapphireTest) -> String {
        if let Ok(p) = Self::get_test_absolute_path(test).join(fixture_file_path).canonicalize() {
            return p.to_string_lossy().into_owned();
        }
        if let Ok(p) = PathBuf::from(format!("{}/{fixture_file_path}", crate::control::director::Director::base_folder())).canonicalize() {
            return p.to_string_lossy().into_owned();
        }
        fixture_file_path.to_string()
    }

    /// getTestAbsolutePath($test): the folder of the test class's file
    fn get_test_absolute_path(test: &SapphireTest) -> PathBuf {
        test.class.path.clone()
    }

    /// testNeedsDB($test)
    fn test_needs_db(test: &SapphireTest) -> bool {
        // test class explicitly enables DB
        if test.get_uses_database() == Some(true) {
            return true;
        }
        // presence of fixture file implicitly enables DB
        if !test.class.fixture_files.is_empty() {
            return true;
        }
        // annotation explicitly disables / enables the DB
        match test.use_database_annotation() {
            Some(v) => v != "false",
            None => false,
        }
    }

    /// resetFixtureFactory($class)
    fn reset_fixture_factory(&mut self, class: &str) {
        self.set_fixture_factory(FixtureFactory::new(), class);
        self.set_loaded(class, false);
    }

    fn set_loaded(&mut self, class: &str, loaded: bool) {
        let class = class.to_lowercase();
        self.loaded.retain(|(c, _)| *c != class);
        self.loaded.push((class, loaded));
    }

    /// getIsLoaded($class)
    fn get_is_loaded(&self, class: &str) -> bool {
        let class = class.to_lowercase();
        self.loaded.iter().any(|(c, l)| *c == class && *l)
    }
}

impl TestState for FixtureTestState {
    fn set_up(&mut self, test: &mut SapphireTest) {
        if !Self::test_needs_db(test) {
            return;
        }
        // Ensure DB is built
        SapphireTest::with_temp_db(|tmp_db| {
            if !tmp_db.is_used(&test.ds) {
                // Build base db
                tmp_db.build(&test.ds);
                // Reset schema
                if !test.class.extra_dataobjects.is_empty() {
                    tmp_db.reset_db_schema(&test.ds, &test.class.extra_dataobjects);
                }
            }
        });
        // DataObject::singleton()->flushCache(): the ORM keeps no caches between queries

        // Ensure DB is built and populated
        if !self.get_is_loaded(&test.class.name) {
            for class_name in test.get_require_default_records_from().to_vec() {
                // requireDefaultRecords() / augmentDefaultRecords() of the instance
                let _ = DataObject::require_default_records(&test.ds, &class_name);
            }
            test.on_before_load_fixtures();
            if let Err(e) = self.load_fixtures(test) {
                panic!("{e}");
            }
        }

        // Begin transactions if enabled
        if test.get_uses_transactions() {
            SapphireTest::with_temp_db(|tmp_db| tmp_db.start_transaction(&test.ds));
        }
    }

    fn tear_down(&mut self, test: &mut SapphireTest) {
        if !Self::test_needs_db(test) {
            return;
        }
        // For transactional states, rollback if possible
        if test.get_uses_transactions() && SapphireTest::with_temp_db(|t| t.rollback_transaction(&test.ds)) {
            return;
        }
        // Force reset if transaction failed, or disabled
        SapphireTest::with_temp_db(|t| t.kill(&test.ds));
        let class = test.class.name.clone();
        self.reset_fixture_factory(&class);
    }

    fn set_up_once(&mut self, class: &TestClass, _ds: &DataStore) {
        self.reset_fixture_factory(&class.name);
    }

    fn tear_down_once(&mut self, class: &TestClass, ds: &DataStore) {
        let lc = class.name.to_lowercase();
        self.fixture_factories.retain(|(c, _)| *c != lc);
        SapphireTest::with_temp_db(|t| t.clear_all_data(ds));
    }

    fn class_name(&self) -> &'static str {
        CLASS
    }

    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }
}
