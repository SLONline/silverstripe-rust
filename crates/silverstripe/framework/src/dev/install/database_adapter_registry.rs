//! `SilverStripe\Dev\Install\DatabaseAdapterRegistry` – the database adapters the installer offers.
//! Modules register themselves in `_register_database.php`; the only one here is framework's
//! MySQLDatabase (autodiscover()). `_configure_database.php` files of modules (autoconfigure())
//! do not exist in Rust.

use std::sync::RwLock;

use ::config::value::{ConfigValue, Key, PhpArray};

use super::database_configuration_helper::DatabaseConfigurationHelper;
use super::my_sql_database_configuration_helper::MySQLDatabaseConfigurationHelper;

/// The PHP class name
pub const CLASS: &str = "SilverStripe\\Dev\\Install\\DatabaseAdapterRegistry";

/// private static $adapters = []
static ADAPTERS: RwLock<Vec<(String, PhpArray)>> = RwLock::new(Vec::new());

fn s(v: &str) -> ConfigValue {
    ConfigValue::Str(v.to_string())
}

fn arr(items: Vec<(&str, ConfigValue)>) -> ConfigValue {
    let mut a = PhpArray::new();
    for (k, v) in items {
        a.insert(Key::from_str_key(k), v);
    }
    ConfigValue::Array(a)
}

/// PHP empty() of an array entry
fn empty(config: &PhpArray, key: &str) -> bool {
    config.get_str(key).is_none_or(|v| v.is_empty())
}

/// `DatabaseAdapterRegistry`: the static API
pub struct DatabaseAdapterRegistry;

impl DatabaseAdapterRegistry {
    /// private static $default_fields
    pub fn get_default_fields() -> PhpArray {
        let ConfigValue::Array(a) = arr(vec![
            ("server", arr(vec![("title", s("Database server")), ("envVar", s("SS_DATABASE_SERVER")), ("default", s("localhost"))])),
            ("username", arr(vec![("title", s("Database username")), ("envVar", s("SS_DATABASE_USERNAME")), ("default", s("root"))])),
            ("password", arr(vec![("title", s("Database password")), ("envVar", s("SS_DATABASE_PASSWORD")), ("default", s("password"))])),
            (
                "database",
                arr(vec![
                    ("title", s("Database name")),
                    ("default", s("SS_mysite")),
                    ("attributes", arr(vec![("onchange", s("this.value = this.value.replace(/[\\/\\\\:*?&quot;<>|. \\t]+/g,'');"))])),
                ]),
            ),
        ]) else {
            unreachable!()
        };
        a
    }

    /// register($config): validates the keys, fills the missing texts and fields
    pub fn register(mut config: PhpArray) -> Result<(), String> {
        let missing: Vec<&str> = ["title", "class", "helperClass", "supported"].into_iter().filter(|k| config.get_str(k).is_none()).collect();
        if !missing.is_empty() {
            return Err(format!("Missing database helper config keys: '{}'", missing.join("', '")));
        }
        let text = |c: &PhpArray, k: &str| c.get_str(k).map(|v| v.to_php_string()).unwrap_or_default();
        // Guess missing module text if not given
        if empty(&config, "missingModuleText") {
            let module_text = if empty(&config, "module") {
                format!("Module for database connector {}is missing.", text(&config, "title"))
            } else {
                format!("The SilverStripe module '{}' is missing.", text(&config, "module"))
            };
            config.insert(
                Key::from_str_key("missingModuleText"),
                s(&format!("{module_text} Please install it via composer or from http://addons.silverstripe.org/.")),
            );
        }
        // Set missing text
        if empty(&config, "missingExtensionText") {
            config.insert(Key::from_str_key("missingExtensionText"), s("The PHP extension is missing, please enable or install it."));
        }
        // set default fields if none are defined already (isset)
        if config.get_str("fields").is_none_or(|v| v.is_null()) {
            config.insert(Key::from_str_key("fields"), ConfigValue::Array(Self::get_default_fields()));
        }
        let class = text(&config, "class");
        let mut adapters = ADAPTERS.write().unwrap();
        match adapters.iter_mut().find(|(c, _)| *c == class) {
            Some(entry) => entry.1 = config,
            None => adapters.push((class, config)),
        }
        Ok(())
    }

    /// unregister($class)
    pub fn unregister(class: &str) {
        ADAPTERS.write().unwrap().retain(|(c, _)| c != class);
    }

    /// autodiscover(): the `_register_database.php` of the installed modules (framework's MySQLDatabase)
    pub fn autodiscover() {
        let mut c = PhpArray::new();
        c.insert(Key::from_str_key("class"), s("MySQLDatabase"));
        c.insert(Key::from_str_key("module"), s("framework"));
        c.insert(Key::from_str_key("title"), s("MySQL 8.0+ (using MySQLi)"));
        c.insert(Key::from_str_key("helperPath"), s("src/Dev/Install/MySQLDatabaseConfigurationHelper.php"));
        c.insert(Key::from_str_key("helperClass"), s(super::my_sql_database_configuration_helper::CLASS));
        // class_exists('MySQLi'): the MySQL client is built in
        c.insert(Key::from_str_key("supported"), ConfigValue::Bool(true));
        c.insert(
            Key::from_str_key("missingExtensionText"),
            s("The <a href=\"http://www.php.net/manual/en/book.mysqli.php\">MySQLi</a>\n\t\t\tPHP extension is not available. Please install or enable it and refresh this page."),
        );
        let _ = Self::register(c);
    }

    /// autoconfigure(&$config): no module ships a `_configure_database.php`, the config stays
    pub fn autoconfigure(config: Option<PhpArray>) -> Option<PhpArray> {
        config
    }

    /// flush(): the cache holds only the `_configure_database.php` paths, which are never cached here
    pub fn flush() {}

    /// get_adapters()
    pub fn get_adapters() -> Vec<(String, PhpArray)> {
        ADAPTERS.read().unwrap().clone()
    }

    /// get_adapter($class)
    pub fn get_adapter(class: &str) -> Option<PhpArray> {
        ADAPTERS.read().unwrap().iter().find(|(c, _)| c == class).map(|(_, a)| a.clone())
    }

    /// getDatabaseConfigurationHelper($databaseClass): a new helperClass of the adapter
    pub fn get_database_configuration_helper(database_class: &str) -> Option<Box<dyn DatabaseConfigurationHelper>> {
        let adapter = Self::get_adapter(database_class)?;
        if empty(&adapter, "helperClass") {
            return None;
        }
        match adapter.get_str("helperClass").and_then(|v| v.as_str()) {
            Some(super::my_sql_database_configuration_helper::CLASS) => Some(Box::new(MySQLDatabaseConfigurationHelper)),
            _ => None,
        }
    }
}

impl crate::core::flushable::Flushable for DatabaseAdapterRegistry {
    fn flush() {
        DatabaseAdapterRegistry::flush();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn register_like_php() {
        let mut c = PhpArray::new();
        c.insert(Key::from_str_key("title"), s("X"));
        assert_eq!(DatabaseAdapterRegistry::register(c.clone()).unwrap_err(), "Missing database helper config keys: 'class', 'helperClass', 'supported'");
        c.insert(Key::from_str_key("class"), s("XDatabase"));
        c.insert(Key::from_str_key("helperClass"), s("XHelper"));
        c.insert(Key::from_str_key("supported"), ConfigValue::Bool(false));
        DatabaseAdapterRegistry::register(c).unwrap();
        let a = DatabaseAdapterRegistry::get_adapter("XDatabase").unwrap();
        assert_eq!(
            a.get_str("missingModuleText").unwrap().as_str(),
            Some("Module for database connector Xis missing. Please install it via composer or from http://addons.silverstripe.org/.")
        );
        assert_eq!(a.get_str("fields").unwrap().as_array().unwrap().len(), 4);
        assert!(DatabaseAdapterRegistry::get_database_configuration_helper("XDatabase").is_none());
        DatabaseAdapterRegistry::unregister("XDatabase");
        assert!(DatabaseAdapterRegistry::get_adapter("XDatabase").is_none());
        DatabaseAdapterRegistry::autodiscover();
        assert!(DatabaseAdapterRegistry::get_database_configuration_helper("MySQLDatabase").is_some());
    }
}
