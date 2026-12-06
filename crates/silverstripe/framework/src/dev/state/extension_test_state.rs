//! `SilverStripe\Dev\State\ExtensionTestState` – the test class's illegal extensions removed and its
//! required extensions added for the class, put back afterwards

use super::test_state::TestState;
use crate::core::class_info::ClassInfo;
use crate::core::extensible::Extensible;
use crate::core::extension::Extension;
use crate::core::injector::injector::Injector;
use crate::dev::sapphire_test::{Extensions, SapphireTest, TestClass};
use crate::orm::DataStore;

/// The PHP class name
pub const CLASS: &str = "SilverStripe\\Dev\\State\\ExtensionTestState";

#[derive(Default)]
/// `ExtensionTestState`: the extensions removed and added for the test class
pub struct ExtensionTestState {
    extensions_to_reapply: Vec<(String, Vec<String>)>,
    extensions_to_remove: Vec<(String, Vec<String>)>,
}

fn push(list: &mut Vec<(String, Vec<String>)>, class: &str, extension: String) {
    match list.iter_mut().find(|(c, _)| c == class) {
        Some((_, l)) => l.push(extension),
        None => list.push((class.to_string(), vec![extension])),
    }
}

impl ExtensionTestState {
    /// setUpOnce($class); a required class or extension that does not exist is a LogicException
    pub fn try_set_up_once(&mut self, class: &TestClass, ds: &DataStore) -> Result<(), String> {
        // May be altered by another class
        let mut is_altered = false;
        self.extensions_to_reapply.clear();
        self.extensions_to_remove.clear();

        // Remove any illegal extensions that are present
        for (data_class, extensions) in &class.illegal_extensions {
            if !ClassInfo::exists(data_class) {
                continue;
            }
            let extensions = match extensions {
                Extensions::All => Extensible::get_extensions(data_class, false),
                Extensions::List(l) => l.clone(),
            };
            for extension in extensions {
                if !ClassInfo::exists(&extension) || !Extensible::has_extension(data_class, &extension, false) {
                    continue;
                }
                push(&mut self.extensions_to_reapply, data_class, extension.clone());
                Extensible::remove_extension(data_class, &extension);
                is_altered = true;
            }
        }

        // Add any required extensions that aren't present
        for (data_class, extensions) in &class.required_extensions {
            if !ClassInfo::exists(data_class) {
                return Err(format!("Test {} requires dataClass {data_class} which doesn't exist", class.name));
            }
            for extension in extensions {
                let extension = Extension::get_classname_without_arguments(extension);
                if !ClassInfo::exists(&extension) {
                    return Err(format!("Test {} requires extension {extension} which doesn't exist", class.name));
                }
                if !Extensible::has_extension(data_class, &extension, false) {
                    push(&mut self.extensions_to_remove, data_class, extension.clone());
                    Extensible::add_extension(data_class, &extension)?;
                    is_altered = true;
                }
            }
        }

        // clear singletons, they're caching old extension info
        // which is used in DbBuild->doBuild()
        let _ = Injector::inst().unregister_objects(&[crate::orm::data_object_schema::DATA_OBJECT, crate::core::extension::CLASS]);

        // If we have altered the schema, but SapphireTest::setUpBeforeClass() would not otherwise
        // reset the schema (if there were extra objects) then force a reset
        if is_altered && class.extra_dataobjects.is_empty() {
            SapphireTest::reset_db_schema(class, ds, true, true);
        }
        Ok(())
    }

    /// `$extensionsToReapply`: class => the illegal extensions removed (added back on tear down)
    pub fn extensions_to_reapply(&self) -> &[(String, Vec<String>)] {
        &self.extensions_to_reapply
    }

    /// `$extensionsToRemove`: class => the required extensions added (removed on tear down)
    pub fn extensions_to_remove(&self) -> &[(String, Vec<String>)] {
        &self.extensions_to_remove
    }
}

impl TestState for ExtensionTestState {
    fn set_up(&mut self, _test: &mut SapphireTest) {}

    fn tear_down(&mut self, _test: &mut SapphireTest) {}

    fn set_up_once(&mut self, class: &TestClass, ds: &DataStore) {
        if let Err(e) = self.try_set_up_once(class, ds) {
            panic!("{e}");
        }
    }

    fn tear_down_once(&mut self, _class: &TestClass, _ds: &DataStore) {
        // Remove extensions added for testing
        for (data_class, extensions) in &self.extensions_to_remove {
            for extension in extensions {
                Extensible::remove_extension(data_class, extension);
            }
        }
        // Reapply ones removed
        for (data_class, extensions) in &self.extensions_to_reapply {
            for extension in extensions {
                let _ = Extensible::add_extension(data_class, extension);
            }
        }
    }

    fn class_name(&self) -> &'static str {
        CLASS
    }

    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }
}
