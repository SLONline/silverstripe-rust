//! `SilverStripe\Dev\Install\DatabaseConfigurationHelper` – the installer's checks of a database
//! configuration (`type`, `server`, `username`, `password`, `database`, ssl_*)

use std::collections::BTreeMap;

/// The PHP class name
pub const CLASS: &str = "SilverStripe\\Dev\\Install\\DatabaseConfigurationHelper";

/// `$databaseConfig`
pub type DatabaseConfig = BTreeMap<String, String>;

/// The PHP result arrays: `['success' => …, 'error' => …]`, `['success' => …, 'alreadyExists' => …]`,
/// `['success' => …, 'applies' => …]`
#[derive(Clone, Debug, PartialEq, Default)]
pub struct CheckResult {
    /// `success`
    pub success: bool,
    /// `error`: the reason of a failure
    pub error: Option<String>,
    /// `alreadyExists`: the database exists already
    pub already_exists: Option<bool>,
    /// `applies`: the check applies to this server
    pub applies: Option<bool>,
}

/// `DatabaseConfigurationHelper` (interface): the checks of a database adapter
pub trait DatabaseConfigurationHelper {
    /// requireDatabaseFunctions(): is the PHP extension of the database available
    fn require_database_functions(&self, config: &DatabaseConfig) -> bool;
    /// requireDatabaseServer(): can the server be reached
    fn require_database_server(&self, config: &DatabaseConfig) -> CheckResult;
    /// requireDatabaseConnection(): can we log in (and is the database name valid)
    fn require_database_connection(&self, config: &DatabaseConfig) -> CheckResult;
    /// getDatabaseVersion(): the server version (false = None)
    fn get_database_version(&self, config: &DatabaseConfig) -> Option<String>;
    /// requireDatabaseVersion(): is the version supported
    fn require_database_version(&self, config: &DatabaseConfig) -> CheckResult;
    /// requireDatabaseOrCreatePermissions(): does the database exist, or may we create it
    fn require_database_or_create_permissions(&self, config: &DatabaseConfig) -> CheckResult;
    /// requireDatabaseAlterPermissions(): may we alter its tables
    fn require_database_alter_permissions(&self, config: &DatabaseConfig) -> CheckResult;
}
