//! `SilverStripe\Dev\Install\MySQLDatabaseConfigurationHelper` – the installer's checks of a MySQL
//! server: connection, version, the database name, CREATE / ALTER grants

use mysql::prelude::Queryable;
use regex::Regex;

use super::database_adapter_registry::DatabaseAdapterRegistry;
use super::database_configuration_helper::{CheckResult, DatabaseConfig, DatabaseConfigurationHelper};

/// The PHP class name
pub const CLASS: &str = "SilverStripe\\Dev\\Install\\MySQLDatabaseConfigurationHelper";

/// `MySQLDatabaseConfigurationHelper`: the DatabaseConfigurationHelper of MySQL
pub struct MySQLDatabaseConfigurationHelper;

fn get<'a>(config: &'a DatabaseConfig, key: &str) -> &'a str {
    config.get(key).map(String::as_str).unwrap_or("")
}

impl MySQLDatabaseConfigurationHelper {
    /// createConnection($databaseConfig, &$error): a connection in ANSI mode, or the error
    pub fn create_connection(&self, config: &DatabaseConfig) -> Result<mysql::Conn, String> {
        match get(config, "type") {
            "MySQLDatabase" => {
                // mysqli takes the host; a port goes after a colon in SS_DATABASE_SERVER only for the ORM
                let server = get(config, "server");
                let (host, port) = match server.rsplit_once(':') {
                    Some((h, p)) if p.parse::<u16>().is_ok() => (h.to_string(), p.parse().unwrap()),
                    _ => (server.to_string(), 3306),
                };
                let opts = mysql::OptsBuilder::new()
                    .ip_or_hostname(Some(if host.is_empty() { "localhost".to_string() } else { host }))
                    .tcp_port(port)
                    .user(Some(get(config, "username")))
                    .pass(Some(get(config, "password")))
                    .prefer_socket(false);
                match mysql::Conn::new(opts) {
                    Ok(mut conn) => {
                        let _ = conn.query_drop("SET sql_mode = 'ANSI'");
                        Ok(conn)
                    }
                    Err(mysql::Error::MySqlError(e)) => Err(e.message),
                    Err(e) => Err(e.to_string()),
                }
            }
            t => Err(format!("Invalid connection type: {t}")),
        }
    }

    /// column($results): the first column of the rows
    fn column(conn: &mut mysql::Conn, sql: &str) -> Vec<String> {
        conn.query::<mysql::Row, _>(sql)
            .unwrap_or_default()
            .into_iter()
            .map(|r| match r.as_ref(0) {
                Some(mysql::Value::Bytes(b)) => String::from_utf8_lossy(b).into_owned(),
                Some(v) => v.as_sql(true).trim_matches('\'').to_string(),
                None => String::new(),
            })
            .collect()
    }

    /// checkValidDatabaseName($database): no filename-unsafe characters, only U+0001–U+FFFF
    pub fn check_valid_database_name(&self, database: &str) -> bool {
        if database.chars().any(|c| matches!(c, '\\' | '/' | '?' | '%' | '*' | ':' | '|' | '"' | '<' | '>' | '.')) {
            return false;
        }
        !database.is_empty() && database.chars().all(|c| ('\u{0001}'..='\u{FFFF}').contains(&c))
    }

    /// checkDatabasePermissionGrant($database, $permission, $grant): does the GRANT statement give
    /// $permission (not "$permission VIEW" / "$permission ROUTINE") or ALL PRIVILEGES on the database
    pub fn check_database_permission_grant(&self, database: &str, permission: &str, grant: &str) -> bool {
        // Filter out invalid database names
        if !self.check_valid_database_name(database) {
            return false;
        }
        // Escape all valid database patterns (permission must exist on all tables)
        let sql_database = database.replace('_', "\\_").replace('%', "\\%");
        let db_pattern = format!(
            "(({})|({})|({})|({}))",
            regex::escape(&format!("\"{sql_database}\".*")),
            regex::escape(&format!("\"{database}\".*")),
            regex::escape("\"%\".*"),
            regex::escape("*.*")
        );
        // the negative lookahead `$permission(?! ((VIEW)|(ROUTINE)))`: such occurrences lose their
        // last letter (still a word character), so they cannot match the permission
        let mut grant = grant.to_string();
        if !permission.is_empty() {
            let blocked = Regex::new(&format!("(?i){} (VIEW|ROUTINE)", permission)).unwrap();
            grant = blocked
                .replace_all(&grant, |c: &regex::Captures| {
                    let m = &c[0];
                    let cut = permission.len() - permission.chars().last().map_or(0, char::len_utf8);
                    format!("{}_{}", &m[..cut], &m[permission.len()..])
                })
                .into_owned();
        }
        let expression = format!("(?i)GRANT[ ,\\w]+((ALL PRIVILEGES)|({permission}))[ ,\\w]+ON {db_pattern}");
        Regex::new(&expression).is_ok_and(|r| r.is_match(&grant))
    }

    /// checkDatabasePermission($conn, $database, $permission): any grant of the current user
    pub fn check_database_permission(&self, conn: &mut mysql::Conn, database: &str, permission: &str) -> bool {
        Self::column(conn, "SHOW GRANTS FOR CURRENT_USER").iter().any(|g| self.check_database_permission_grant(database, permission, g))
    }
}

/// version_compare($version, '5.0', '>=') for "8.0.36"-like versions
fn version_at_least(version: &str, min: &[u64]) -> bool {
    let parts: Vec<u64> = version.split(|c: char| !c.is_ascii_digit()).filter(|p| !p.is_empty()).map(|p| p.parse().unwrap_or(0)).collect();
    for (i, m) in min.iter().enumerate() {
        let v = parts.get(i).copied().unwrap_or(0);
        if v != *m {
            return v > *m;
        }
    }
    true
}

impl DatabaseConfigurationHelper for MySQLDatabaseConfigurationHelper {
    fn require_database_functions(&self, config: &DatabaseConfig) -> bool {
        DatabaseAdapterRegistry::get_adapter(get(config, "type"))
            .and_then(|a| a.get_str("supported").cloned())
            .is_some_and(|v| !v.is_empty())
    }

    fn require_database_server(&self, config: &DatabaseConfig) -> CheckResult {
        match self.create_connection(config) {
            Ok(_) => CheckResult { success: true, ..Default::default() },
            Err(e) => CheckResult { success: false, error: Some(e), ..Default::default() },
        }
    }

    fn get_database_version(&self, config: &DatabaseConfig) -> Option<String> {
        let mut conn = self.create_connection(config).ok()?;
        // mysqli::$server_info
        conn.query_first::<String, _>("SELECT VERSION()").ok().flatten()
    }

    fn require_database_version(&self, config: &DatabaseConfig) -> CheckResult {
        let (success, error) = match self.get_database_version(config).filter(|v| !v.is_empty() && v != "0") {
            Some(version) => {
                let ok = version_at_least(&version, &[5, 0]);
                (ok, if ok { String::new() } else { format!("Your MySQL server version is {version}. It's recommended you use at least MySQL 8.0.") })
            }
            None => (false, "Could not determine your MySQL version.".to_string()),
        };
        CheckResult { success, error: Some(error), ..Default::default() }
    }

    fn require_database_connection(&self, config: &DatabaseConfig) -> CheckResult {
        let (mut success, mut error) = match self.create_connection(config) {
            Ok(_) => (true, None),
            Err(e) => (false, Some(e)),
        };
        // Check database name only uses valid characters
        if success && !self.check_valid_database_name(get(config, "database")) {
            success = false;
            error = Some("Invalid characters in database name.".to_string());
        }
        CheckResult { success, error, ..Default::default() }
    }

    fn require_database_or_create_permissions(&self, config: &DatabaseConfig) -> CheckResult {
        let mut success = false;
        let mut already_exists = false;
        if let Ok(mut conn) = self.create_connection(config) {
            let database = get(config, "database");
            if Self::column(&mut conn, "SHOW DATABASES").iter().any(|d| d == database) {
                success = true;
                already_exists = true;
            } else {
                // If no database exists then check DDL permissions
                success = self.check_database_permission(&mut conn, database, "CREATE");
            }
        }
        CheckResult { success, already_exists: Some(already_exists), ..Default::default() }
    }

    fn require_database_alter_permissions(&self, config: &DatabaseConfig) -> CheckResult {
        let success = match self.create_connection(config) {
            Ok(mut conn) => self.check_database_permission(&mut conn, get(config, "database"), "ALTER"),
            Err(_) => false,
        };
        CheckResult { success, applies: Some(true), ..Default::default() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grants_like_php() {
        let h = MySQLDatabaseConfigurationHelper;
        // the cases of MySQLDatabaseConfigurationHelperTest
        let g = |db, p, grant| h.check_database_permission_grant(db, p, grant);
        assert!(g("database_name", "create", "GRANT ALL PRIVILEGES ON *.* TO 'root'@'localhost' WITH GRANT OPTION"));
        assert!(g("database_name", "CREATE", "GRANT CREATE, SELECT ON \"database_name\".* TO 'user'@'localhost'"));
        assert!(!g("database_name", "CREATE", "GRANT CREATE VIEW, SELECT ON \"database_name\".* TO 'user'@'localhost'"));
        assert!(!g("database_name", "CREATE", "GRANT CREATE ROUTINE ON *.* TO 'user'@'localhost'"));
        assert!(g("database_name", "CREATE", "GRANT CREATE ROUTINE, CREATE ON *.* TO 'user'@'localhost'"));
        assert!(g("database_name", "ALTER", "GRANT ALTER, CREATE ON \"database\\_name\".* TO 'user'@'localhost'"));
        assert!(!g("database_name", "ALTER", "GRANT ALTER ON \"database_name\".\"table\" TO 'user'@'localhost'"));
        assert!(!g("database.name", "ALTER", "GRANT ALL PRIVILEGES ON *.* TO 'root'@'localhost'"));
        assert!(h.check_valid_database_name("SS_mysite"));
        assert!(!h.check_valid_database_name("a/b"));
        assert!(!h.check_valid_database_name(""));
        assert!(version_at_least("8.0.36", &[5, 0]) && !version_at_least("4.1.22", &[5, 0]));
    }

    #[test]
    fn connection_errors_like_php() {
        let h = MySQLDatabaseConfigurationHelper;
        let c = |pw: &str| -> DatabaseConfig {
            [("type", "MySQLDatabase"), ("server", "127.0.0.1"), ("username", "root"), ("password", pw), ("database", "x")]
                .into_iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect()
        };
        let r = h.require_database_connection(&c("bad"));
        // the server's message names the client host ('localhost' locally, the bridge address in a container)
        let error = r.error.clone().unwrap_or_default();
        assert!(!r.success && error.starts_with("Access denied for user 'root'@'") && error.ends_with("' (using password: YES)"), "{r:?}");
        assert_eq!((r.already_exists, r.applies), (None, None));
        assert!(h.require_database_connection(&c("root")).success);
        assert!(h.require_database_version(&c("root")).success);
        assert_eq!(h.require_database_alter_permissions(&c("root")), CheckResult { success: true, applies: Some(true), ..Default::default() });
    }
}
