//! silverstripe/framework – the parts needed for frontend rendering.
//!
//! Modules follow `vendor/silverstripe/framework/src` (Control, Forms, ORM, Security, View).
//! The template engine (silverstripe/template-engine) lives in `view` too, because form fields
//! and the Security controller render through it.

pub mod cli;
pub mod control;
pub mod array_data;
pub mod core;
/// SilverStripe\Dev
pub mod dev;
pub mod forms;
pub mod i18n;
pub mod intl_date_formatter;
pub mod intl_locale;
pub mod json;
pub mod logging;
pub mod manifest;
pub mod model;
pub mod orm;
pub mod php_hash;
pub mod php_ops;
pub mod php_regex;
pub mod php_serialize;
pub mod poly_execution;
/// SilverStripe\ORM\Search (outside `orm` until the ORM port settles there)
pub mod search;
pub mod security;
pub mod session_manager;
pub mod view;

/// The project folder (BASE_PATH): `SS_BASE_PATH`, else the current folder or the first of its
/// ancestors with `vendor/silverstripe/framework` (a project made by `ss-rust new` or composer, as
/// PHP's BASE_PATH is the folder of `vendor/`), else the PHP project (`ss-php`) next to this
/// checkout: the first ancestor of the crate directory that has an `ss-php` sibling (works from git
/// worktrees too).
pub fn default_base_path() -> std::path::PathBuf {
    if let Ok(p) = std::env::var("SS_BASE_PATH") {
        return p.into();
    }
    if let Some(project) = std::env::current_dir()
        .ok()
        .and_then(|cwd| cwd.ancestors().find(|d| d.join("vendor/silverstripe/framework").is_dir()).map(|d| d.to_path_buf()))
    {
        return project;
    }
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .map(|d| d.join("ss-php"))
        .find(|d| d.is_dir())
        .unwrap_or_else(|| "../ss-php".into())
}
