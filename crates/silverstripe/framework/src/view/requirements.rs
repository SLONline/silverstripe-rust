//! `SilverStripe\View\Requirements` – the static facade over the backend. Requirements are collected
//! per response (`Renderer::requirements`), so `backend()` is the backend of the current render; outside a
//! render the facade calls do nothing (PHP has one backend per request).

use std::cell::RefCell;
use std::rc::Rc;

pub use super::requirements_backend::{Attributes, CombinedFileSpec, RequirementsBackend};
use crate::core::config::config::Config;

/// Requirements::backend()
pub type Requirements = RequirementsBackend;

/// The PHP class name `SilverStripe\View\Requirements`.
pub const CLASS: &str = "SilverStripe\\View\\Requirements";

/// Requirements::backend(): the backend of the current render
pub fn backend() -> Option<Rc<RefCell<RequirementsBackend>>> {
    crate::view::render::current_requirements()
}

/// Requirements::set_backend(): replaces the backend of the current render
pub fn set_backend(backend_: RequirementsBackend) {
    if let Some(b) = backend() {
        *b.borrow_mut() = backend_;
    }
}

fn with<R: Default>(f: impl FnOnce(&mut RequirementsBackend) -> R) -> R {
    backend().map(|b| f(&mut b.borrow_mut())).unwrap_or_default()
}

fn try_with(f: impl FnOnce(&mut RequirementsBackend) -> Result<(), String>) -> Result<(), String> {
    backend().map(|b| f(&mut b.borrow_mut())).unwrap_or(Ok(()))
}

/// Requirements::flush(): deletes the combined files unless `disable_flush_combined`
pub fn flush() {
    let disabled = Config::for_class(CLASS).get_bool("disable_flush_combined");
    if !disabled {
        match backend() {
            Some(b) => b.borrow().delete_all_combined_files(),
            None => RequirementsBackend::default().delete_all_combined_files(),
        }
    }
}

/// `Requirements::set_combined_files_enabled()` on the backend of the current render (does nothing outside a render).
pub fn set_combined_files_enabled(enable: bool) {
    with(|b| b.set_combined_files_enabled(enable))
}
/// `Requirements::get_combined_files_enabled()` of the current render's backend (false outside a render).
pub fn get_combined_files_enabled() -> bool {
    with(|b| b.get_combined_files_enabled())
}
/// `Requirements::set_combined_files_folder()` on the backend of the current render (does nothing outside a render).
pub fn set_combined_files_folder(folder: Option<&str>) {
    with(|b| b.set_combined_files_folder(folder))
}
/// `Requirements::set_suffix_requirements()` on the backend of the current render (does nothing outside a render).
pub fn set_suffix_requirements(var: bool) {
    with(|b| b.set_suffix_requirements(var))
}
/// `Requirements::get_suffix_requirements()` of the current render's backend (false outside a render).
pub fn get_suffix_requirements() -> bool {
    with(|b| b.get_suffix_requirements())
}
/// `Requirements::set_write_js_to_body()` on the backend of the current render (does nothing outside a render).
pub fn set_write_js_to_body(var: bool) {
    with(|b| {
        b.set_write_javascript_to_body(var);
    })
}
/// `Requirements::set_force_js_to_bottom()` on the backend of the current render (does nothing outside a render).
pub fn set_force_js_to_bottom(var: bool) {
    with(|b| {
        b.set_force_js_to_bottom(var);
    })
}
/// `Requirements::javascript($file, $options)` on the backend of the current render (does nothing outside a render).
pub fn javascript(file: &str, options: Attributes) {
    with(|b| b.javascript_with(file, options))
}
/// `Requirements::customScript()` on the backend of the current render (does nothing outside a render).
pub fn custom_script(script: &str, uniqueness_id: Option<&str>) {
    with(|b| b.custom_script(script, uniqueness_id))
}
/// `Requirements::customScriptWithAttributes()` on the backend of the current render (does nothing outside a render).
pub fn custom_script_with_attributes(script: &str, attributes: Attributes, uniqueness_id: Option<&str>) {
    with(|b| b.custom_script_with_attributes(script, attributes, uniqueness_id))
}
/// `Requirements::customCSS()` on the backend of the current render (does nothing outside a render).
pub fn custom_css(script: &str, uniqueness_id: Option<&str>) {
    with(|b| b.custom_css(script, uniqueness_id))
}
/// `Requirements::insertHeadTags()` on the backend of the current render (does nothing outside a render).
pub fn insert_head_tags(html: &str, uniqueness_id: Option<&str>) {
    with(|b| b.insert_head_tags(html, uniqueness_id))
}
/// `Requirements::javascriptTemplate()` on the backend of the current render (does nothing outside a render).
pub fn javascript_template(file: &str, vars: &[(String, String)], uniqueness_id: Option<&str>) -> Result<(), String> {
    try_with(|b| b.javascript_template(file, vars, uniqueness_id))
}
/// `Requirements::css($file, $media, $options)` on the backend of the current render (does nothing outside a render).
pub fn css(file: &str, media: Option<&str>, options: Attributes) {
    with(|b| b.css_with(file, media, options))
}
/// `Requirements::themedCSS()` on the backend of the current render (does nothing outside a render).
pub fn themed_css(name: &str, media: Option<&str>) -> Result<(), String> {
    try_with(|b| b.themed_css(name, media))
}
/// `Requirements::themedJavascript()` on the backend of the current render (does nothing outside a render).
pub fn themed_javascript(name: &str, type_: Option<&str>) -> Result<(), String> {
    try_with(|b| b.themed_javascript(name, type_))
}
/// `Requirements::clear()` on the backend of the current render (does nothing outside a render).
pub fn clear(file_or_id: Option<&str>) {
    with(|b| b.clear(file_or_id))
}
/// `Requirements::restore()` on the backend of the current render (does nothing outside a render).
pub fn restore() {
    with(|b| b.restore())
}
/// `Requirements::block()` on the backend of the current render (does nothing outside a render).
pub fn block(file_or_id: &str) {
    with(|b| b.block(file_or_id))
}
/// `Requirements::unblock()` on the backend of the current render (does nothing outside a render).
pub fn unblock(file_or_id: &str) {
    with(|b| b.unblock(file_or_id))
}
/// `Requirements::unblock_all()` on the backend of the current render (does nothing outside a render).
pub fn unblock_all() {
    with(|b| b.unblock_all())
}
/// `Requirements::includeInHTML()`: the content with the current render's requirements inserted (unchanged outside a render).
pub fn include_in_html(content: String) -> String {
    match backend() {
        Some(b) => b.borrow_mut().include_in_html(content),
        None => content,
    }
}
/// `Requirements::include_in_response()`: the `X-Include-JS` / `X-Include-CSS` headers of the current render's requirements (none outside a render).
pub fn include_in_response() -> Vec<(&'static str, String)> {
    with(|b| b.include_in_response())
}
/// `Requirements::add_i18n_javascript()` on the backend of the current render (does nothing outside a render).
pub fn add_i18n_javascript(lang_dir: &str, locale: &str, default_locale: &str, return_files: bool) -> Vec<String> {
    with(|b| b.add_i18n_javascript(lang_dir, locale, default_locale, return_files))
}
/// `Requirements::combine_files()` on the backend of the current render (does nothing outside a render).
pub fn combine_files(combined_file_name: &str, files: &[CombinedFileSpec], options: Attributes) -> Result<(), String> {
    try_with(|b| b.combine_files(combined_file_name, files, options))
}
/// `Requirements::process_combined_files()` on the backend of the current render (does nothing outside a render).
pub fn process_combined_files() -> Result<(), String> {
    try_with(|b| b.process_combined_files())
}
/// `Requirements::delete_all_combined_files()` on the backend of the current render (does nothing outside a render).
pub fn delete_all_combined_files() {
    with(|b| b.delete_all_combined_files())
}
/// `Requirements::clear_combined_files()` on the backend of the current render (does nothing outside a render).
pub fn clear_combined_files() {
    with(|b| b.clear_combined_files())
}
/// `Requirements::set_write_header_comment()` on the backend of the current render (does nothing outside a render).
pub fn set_write_header_comment(write: bool) {
    with(|b| {
        b.set_write_header_comment(write);
    })
}
/// `Requirements::get_custom_scripts()`: the custom scripts of the current render's backend (empty outside a render).
pub fn get_custom_scripts() -> Vec<String> {
    with(|b| b.get_custom_scripts().iter().map(|(_, s)| s.clone()).collect())
}
/// Requirements::get_combine_files() (getCombinedFiles())
pub fn get_combine_files() -> Vec<String> {
    with(|b| b.get_combined_files().keys().map(super::requirements_backend::key_str).collect())
}
/// `Requirements::get_write_js_to_body()` of the current render's backend (false outside a render).
pub fn get_write_js_to_body() -> bool {
    with(|b| b.get_write_javascript_to_body())
}
/// `Requirements::get_force_js_to_bottom()` of the current render's backend (false outside a render).
pub fn get_force_js_to_bottom() -> bool {
    with(|b| b.get_force_js_to_bottom())
}
/// `Requirements::get_write_header_comments()` of the current render's backend (false outside a render).
pub fn get_write_header_comments() -> bool {
    with(|b| b.get_write_header_comment())
}
/// Requirements::set_write_header_comments() (an instance method in PHP)
pub fn set_write_header_comments(write: bool) {
    set_write_header_comment(write)
}
/// Requirements::get_minify_combined_js_files(): the backend of SS6 has no minifier, so PHP fails with an
/// undefined method
pub fn get_minify_combined_js_files() -> Result<bool, String> {
    Err(format!("Call to undefined method {}::getMinifyCombinedJSFiles()", super::requirements_backend::CLASS))
}
/// Requirements::set_minify_combined_js_files(): undefined in the SS6 backend (see get_minify_combined_js_files())
pub fn set_minify_combined_js_files(_minify: bool) -> Result<(), String> {
    Err(format!("Call to undefined method {}::setMinifyCombinedJSFiles()", super::requirements_backend::CLASS))
}
/// Requirements::debug()
pub fn debug(view: &crate::dev::debug::DebugRenderer, is_live: bool, caller: &crate::dev::debug::Caller) -> String {
    with(|b| b.debug(view, is_live, caller))
}
