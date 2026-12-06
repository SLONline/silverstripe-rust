//! `SilverStripe\Core\Environment` – the variables set by EnvironmentLoader (Environment::$env)
//! in front of the process environment, and the CLI check

use std::collections::HashMap;
use std::sync::{OnceLock, RwLock};

use crate::php_serialize::PhpValue;

fn env() -> &'static RwLock<HashMap<String, PhpValue>> {
    static ENV: OnceLock<RwLock<HashMap<String, PhpValue>>> = OnceLock::new();
    ENV.get_or_init(|| RwLock::new(HashMap::new()))
}

static IS_CLI_OVERRIDE: RwLock<Option<bool>> = RwLock::new(None);

/// `protected static $memoryLimitMax` (bytes; None: the ini value)
static MEMORY_LIMIT_MAX: RwLock<Option<i64>> = RwLock::new(None);
/// `protected static $timeLimitMax`
static TIME_LIMIT_MAX: RwLock<Option<i64>> = RwLock::new(None);
/// ini `memory_limit` of the PHP configuration (php8.5.3.ini: 256M)
static INI_MEMORY_LIMIT: RwLock<Option<String>> = RwLock::new(None);
/// ini `max_execution_time` (php8.5.3.ini: 120; the CLI SAPI forces 0)
static INI_MAX_EXECUTION_TIME: RwLock<Option<i64>> = RwLock::new(None);

/// `SilverStripe\Core\Environment`: environment variables, the CLI check and the memory/time limits.
pub struct Environment;

impl Environment {
    /// getEnv(): Environment::$env, then $_ENV/$_SERVER/getenv(); None stands for `false`
    pub fn get_env(name: &str) -> Option<PhpValue> {
        if let Some(v) = env().read().unwrap().get(name) {
            return Some(v.clone());
        }
        std::env::var(name).ok().map(PhpValue::Str)
    }

    /// setEnv()
    pub fn set_env(name: &str, value: PhpValue) {
        env().write().unwrap().insert(name.to_string(), value);
    }

    /// hasEnv()
    pub fn has_env(name: &str) -> bool {
        env().read().unwrap().contains_key(name) || std::env::var_os(name).is_some()
    }

    /// putEnv(): `NAME=value` pairs (parse_ini_string(): quoted or bare values)
    pub fn put_env(s: &str) {
        for line in s.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
                continue;
            }
            if let Some((k, v)) = line.split_once('=') {
                let v = v.trim();
                let v = v.strip_prefix('"').and_then(|x| x.strip_suffix('"')).unwrap_or(v);
                Self::set_env(k.trim(), PhpValue::Str(v.to_string()));
            }
        }
    }

    /// The variables set through setEnv() (getVariables()['env'])
    pub fn get_variables() -> HashMap<String, PhpValue> {
        env().read().unwrap().clone()
    }

    /// setVariables(['env' => …])
    pub fn set_variables(vars: HashMap<String, PhpValue>) {
        *env().write().unwrap() = vars;
    }

    /// isCli()
    pub fn is_cli() -> bool {
        if let Some(o) = *IS_CLI_OVERRIDE.read().unwrap() {
            return o;
        }
        crate::orm::db::DB::is_cli()
    }

    /// ini_get('memory_limit')
    pub fn ini_memory_limit() -> String {
        INI_MEMORY_LIMIT.read().unwrap().clone().unwrap_or_else(|| "256M".into())
    }

    /// ini_get('max_execution_time')
    pub fn ini_max_execution_time() -> i64 {
        INI_MAX_EXECUTION_TIME.read().unwrap().unwrap_or(if Self::is_cli() { 0 } else { 120 })
    }

    /// increaseMemoryLimitTo($memoryLimit = -1): raise memory_limit (never lower it), up to
    /// getMemoryLimitMax()
    pub fn increase_memory_limit_to(memory_limit: &str) -> bool {
        use super::convert::{bytes2memstring, memstring2bytes};
        let mut memory_limit = memstring2bytes(memory_limit);
        let cur_limit = memstring2bytes(&Self::ini_memory_limit());
        // Can't go higher than infinite
        if cur_limit < 0 {
            return true;
        }
        // Check hard maximums
        let max = Self::get_memory_limit_max();
        if max > 0 && (memory_limit < 0 || memory_limit > max) {
            memory_limit = max;
        }
        // Increase the memory limit if it's too low
        if memory_limit < 0 {
            *INI_MEMORY_LIMIT.write().unwrap() = Some("-1".into());
        } else if memory_limit > cur_limit {
            *INI_MEMORY_LIMIT.write().unwrap() = Some(bytes2memstring(memory_limit as f64, 0));
        }
        true
    }

    /// setMemoryLimitMax($memoryLimit): bytes or a memstring (`512M`); None for the ini value
    pub fn set_memory_limit_max(memory_limit: Option<&str>) {
        let v = memory_limit.map(|m| if m.trim().parse::<f64>().is_ok() { m.trim().parse::<f64>().unwrap() as i64 } else { super::convert::memstring2bytes(m) });
        *MEMORY_LIMIT_MAX.write().unwrap() = v;
    }

    /// getMemoryLimitMax()
    pub fn get_memory_limit_max() -> i64 {
        match *MEMORY_LIMIT_MAX.read().unwrap() {
            None => super::convert::memstring2bytes(&Self::ini_memory_limit()),
            Some(m) => m,
        }
    }

    /// increaseTimeLimitTo($timeLimit = null): false above getTimeLimitMax(); None/0 removes the limit
    pub fn increase_time_limit_to(time_limit: Option<i64>) -> bool {
        // Check vs max limit
        let max = Self::get_time_limit_max().unwrap_or(0);
        if max > 0 && time_limit.unwrap_or(0) > max {
            return false;
        }
        match time_limit.filter(|t| *t != 0) {
            None => *INI_MAX_EXECUTION_TIME.write().unwrap() = Some(0),
            Some(t) => {
                let curr = Self::ini_max_execution_time();
                // Only increase if its smaller
                if curr > 0 && curr < t {
                    *INI_MAX_EXECUTION_TIME.write().unwrap() = Some(t);
                }
            }
        }
        true
    }

    /// setTimeLimitMax($timeLimit)
    pub fn set_time_limit_max(time_limit: Option<i64>) {
        *TIME_LIMIT_MAX.write().unwrap() = time_limit;
    }

    /// getTimeLimitMax()
    pub fn get_time_limit_max() -> Option<i64> {
        *TIME_LIMIT_MAX.read().unwrap()
    }

    /// Overrides `is_cli()` (None: back to detection); Rust-only, for tests.
    pub fn set_is_cli(v: Option<bool>) {
        *IS_CLI_OVERRIDE.write().unwrap() = v;
    }
}

#[cfg(test)]
mod limit_tests {
    use super::Environment;

    #[test]
    fn raises_limits_like_php() {
        // PHP 8.5 (memory_limit 256M): the max is the ini value, so increaseMemoryLimitTo('512M') and
        // ('128M') keep 256M; with a max of 1G, (-1) → 1G
        assert_eq!(Environment::get_memory_limit_max(), 268435456);
        Environment::increase_memory_limit_to("512M");
        assert_eq!(Environment::ini_memory_limit(), "256M");
        Environment::increase_memory_limit_to("128M");
        assert_eq!(Environment::ini_memory_limit(), "256M");
        Environment::set_memory_limit_max(Some("1G"));
        Environment::increase_memory_limit_to("-1");
        assert_eq!(Environment::ini_memory_limit(), "1G");
        Environment::set_time_limit_max(Some(100));
        assert!(!Environment::increase_time_limit_to(Some(200)));
        assert!(Environment::increase_time_limit_to(Some(50)));
    }
}
