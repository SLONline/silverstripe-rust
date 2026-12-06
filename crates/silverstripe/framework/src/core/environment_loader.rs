//! `SilverStripe\Core\EnvironmentLoader` – loads a `.env` file (M1\Env\Parser) into Environment;
//! a variable already set wins unless `overload`

use std::path::Path;

use super::env_parser::{ParseException, Parser};
use super::environment::Environment;
use crate::php_serialize::PhpValue;

/// `SilverStripe\Core\EnvironmentLoader`: loads `.env` files into `Environment`.
pub struct EnvironmentLoader;

impl EnvironmentLoader {
    /// loadFile(): None when the file is missing or unreadable
    pub fn load_file(path: &Path, overload: bool) -> Option<Result<Vec<(String, PhpValue)>, ParseException>> {
        let content = std::fs::read_to_string(path).ok()?;
        let variables = match Parser::parse(&content) {
            Ok(v) => v,
            Err(e) => return Some(Err(e)),
        };
        let mut result = vec![];
        for (name, value) in variables {
            if !overload {
                if let Some(existing) = Environment::get_env(&name) {
                    result.push((name, existing));
                    continue;
                }
            }
            Environment::set_env(&name, value.clone());
            result.push((name, value));
        }
        Some(Ok(result))
    }
}
