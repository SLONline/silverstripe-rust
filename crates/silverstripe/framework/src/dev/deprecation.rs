//! `SilverStripe\Dev\Deprecation` – deprecation notices: buffered per message while enabled (dev only),
//! then emitted as E_USER_DEPRECATED by outputNotices() at the end of the request.
//!
//! PHP reads the caller from debug_backtrace(); in Rust the caller describes itself with a [`Trace`]
//! (the deprecated method, the method that called it and that caller's file).

use std::cell::RefCell;

use crate::security::sha1_hex;

use crate::control::director::Director;
use crate::core::environment::Environment;
use crate::php_serialize::PhpValue;

/// `Deprecation::SCOPE_METHOD`: the notice names the deprecated method (`Trace::method`)
pub const SCOPE_METHOD: i64 = 1;
/// `Deprecation::SCOPE_CLASS`: the notice names the deprecated class (`Trace::class`)
pub const SCOPE_CLASS: i64 = 2;
/// `Deprecation::SCOPE_GLOBAL`: the notice names no method or class
pub const SCOPE_GLOBAL: i64 = 4;
/// `Deprecation::SCOPE_CONFIG`: a deprecated config property (buffered even when deprecations are disabled)
pub const SCOPE_CONFIG: i64 = 8;

/// What debug_backtrace() would give notice(): `get_called_method_from_trace($backtrace, 1)` (the
/// deprecated method, `Class->method` / `Class::method`), its class (SCOPE_CLASS), the method that
/// called it (level 2, or 4 inside withSuppressedNotice()) and the file of that call
#[derive(Clone, Debug, Default)]
pub struct Trace {
    /// the deprecated method (`Class->method` / `Class::method`)
    pub method: Option<String>,
    /// the class of the deprecated method
    pub class: Option<String>,
    /// the method that called the deprecated one
    pub called_from: Option<String>,
    /// the file of that call
    pub file: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
/// An entry of the notice buffer (userErrorMessageBuffer)
pub struct BufferedNotice {
    /// `key`: sha1() of the message
    pub key: String,
    /// `message`
    pub message: String,
    /// `isCalledFromSupportedCode`: the caller's file is in a supported module
    pub is_called_from_supported_code: bool,
    /// `calledWithNoticeSuppression`: raised inside withSuppressedNotice()
    pub called_with_notice_suppression: bool,
}

#[derive(Default)]
struct State {
    currently_enabled: bool,
    should_show_for_http: bool,
    should_show_for_cli: Option<bool>,
    inside_notice: bool,
    inside_notice_suppression: bool,
    is_triggering_error: bool,
    buffer: Vec<BufferedNotice>,
    have_set_shutdown_function: bool,
    show_no_replacement_notices: bool,
    show_notices_called_from_supported_code: bool,
    supported_module_directories: Vec<String>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    STATE.with(|s| f(&mut s.borrow_mut()))
}

/// PHP truthiness of an environment value
fn env_truthy(v: Option<PhpValue>) -> bool {
    v.is_some_and(|v| v.truthy())
}

/// varAsBoolean()
fn var_as_boolean(val: Option<PhpValue>) -> bool {
    if let Some(PhpValue::Str(s)) = &val {
        match s.to_lowercase().as_str() {
            "on" | "true" | "1" => return true,
            "off" | "false" | "0" => return false,
            _ => {}
        }
    }
    env_truthy(val)
}

/// `Deprecation`: the static API; its state is per thread
pub struct Deprecation;

impl Deprecation {
    /// enable($showNoReplacementNotices = false)
    pub fn enable(show_no_replacement_notices: bool) {
        with(|s| {
            s.currently_enabled = true;
            s.show_no_replacement_notices = show_no_replacement_notices;
        });
    }

    /// disable()
    pub fn disable() {
        with(|s| s.currently_enabled = false);
    }

    /// withSuppressedNotice($func)
    pub fn with_suppressed_notice<R>(func: impl FnOnce() -> R) -> R {
        if with(|s| s.inside_notice_suppression) {
            return func();
        }
        with(|s| s.inside_notice_suppression = true);
        struct Reset;
        impl Drop for Reset {
            fn drop(&mut self) {
                with(|s| s.inside_notice_suppression = false);
            }
        }
        let _reset = Reset;
        func()
    }

    /// fileIsInSupportedModule(): `/vendor/<packagist>/` of the supported modules (repositories.json of
    /// silverstripe/supported-modules) or `/silverstripe-framework/`
    pub fn file_is_in_supported_module(file: &str) -> bool {
        if with(|s| s.supported_module_directories.is_empty()) {
            let path = std::path::Path::new(&Director::base_folder()).join("vendor/silverstripe/supported-modules/repositories.json");
            let mut dirs: Vec<String> = std::fs::read_to_string(path)
                .ok()
                .and_then(|j| serde_json::from_str::<serde_json::Value>(&j).ok())
                .and_then(|j| j.get("supportedModules").and_then(|m| m.as_array()).cloned())
                .unwrap_or_default()
                .iter()
                .map(|m| format!("/vendor/{}/", m.get("packagist").and_then(|p| p.as_str()).unwrap_or("")))
                .collect();
            dirs.push("/silverstripe-framework/".into());
            with(|s| s.supported_module_directories = dirs);
        }
        with(|s| s.supported_module_directories.iter().any(|d| file.contains(d.as_str())))
    }

    /// isEnabled(): SS_DEPRECATION_ENABLED or enable(), and only in dev
    pub fn is_enabled() -> bool {
        let has_env = Environment::has_env("SS_DEPRECATION_ENABLED");
        if has_env && !env_truthy(Environment::get_env("SS_DEPRECATION_ENABLED")) {
            return false;
        }
        if !has_env && !with(|s| s.currently_enabled) {
            return false;
        }
        Director::is_dev()
    }

    /// isTriggeringError()
    pub fn is_triggering_error() -> bool {
        with(|s| s.is_triggering_error)
    }

    /// `setShouldShowForHttp()`
    pub fn set_should_show_for_http(value: bool) {
        with(|s| s.should_show_for_http = value);
    }

    /// `setShouldShowForCli()`
    pub fn set_should_show_for_cli(value: bool) {
        with(|s| s.should_show_for_cli = Some(value));
    }

    /// shouldShowForHttp()
    pub fn should_show_for_http() -> bool {
        if Environment::has_env("SS_DEPRECATION_SHOW_HTTP") {
            return var_as_boolean(Environment::get_env("SS_DEPRECATION_SHOW_HTTP"));
        }
        with(|s| s.should_show_for_http)
    }

    /// shouldShowForCli(): true by default
    pub fn should_show_for_cli() -> bool {
        if Environment::has_env("SS_DEPRECATION_SHOW_CLI") {
            return var_as_boolean(Environment::get_env("SS_DEPRECATION_SHOW_CLI"));
        }
        with(|s| s.should_show_for_cli.unwrap_or(true))
    }

    /// `getShowNoticesCalledFromSupportedCode()`
    pub fn get_show_notices_called_from_supported_code() -> bool {
        with(|s| s.show_notices_called_from_supported_code)
    }

    /// `setShowNoticesCalledFromSupportedCode()`
    pub fn set_show_notices_called_from_supported_code(value: bool) {
        with(|s| s.show_notices_called_from_supported_code = value);
    }

    /// The buffered notices (userErrorMessageBuffer)
    pub fn buffer() -> Vec<BufferedNotice> {
        with(|s| s.buffer.clone())
    }

    /// Whether outputNotices() is registered to run at shutdown
    pub fn has_shutdown_function() -> bool {
        with(|s| s.have_set_shutdown_function)
    }

    /// outputNotices(): the messages to raise as E_USER_DEPRECATED, in order; empties the buffer.
    /// `trigger` is user_error() (isTriggeringError() is true while it runs).
    pub fn output_notices(mut trigger: impl FnMut(&str)) {
        if !Self::is_enabled() {
            return;
        }
        let notices = with(|s| std::mem::take(&mut s.buffer));
        let (show_no_replacement, show_supported) = with(|s| (s.show_no_replacement_notices, s.show_notices_called_from_supported_code));
        for n in notices {
            if n.called_with_notice_suppression && !show_no_replacement {
                continue;
            }
            if n.is_called_from_supported_code && !show_supported {
                continue;
            }
            with(|s| s.is_triggering_error = true);
            trigger(&n.message);
            with(|s| s.is_triggering_error = false);
        }
    }

    /// notice($atVersion, $string, $scope)
    pub fn notice(_at_version: &str, string: &str, scope: i64, trace: &Trace) {
        if with(|s| s.inside_notice) {
            return;
        }
        with(|s| s.inside_notice = true);
        let suppressed = with(|s| s.inside_notice_suppression);
        let data = if scope == SCOPE_CONFIG {
            Some(BufferedNotice {
                key: sha1_hex(&string),
                message: string.to_string(),
                is_called_from_supported_code: false,
                called_with_notice_suppression: suppressed,
            })
        } else if !Self::is_enabled() {
            None
        } else {
            let caller = match scope {
                SCOPE_METHOD => trace.method.clone().filter(|m| !m.is_empty()),
                SCOPE_CLASS => Some(trace.class.clone().unwrap_or_else(|| "(unknown)".into())),
                _ => None,
            };
            let mut string = string.to_string();
            if !string.ends_with('.') {
                string.push('.');
            }
            if let Some(from) = trace.called_from.as_deref().filter(|f| !f.is_empty()) {
                string.push_str(&format!(" Called from {from}."));
            }
            if let Some(c) = caller {
                string = format!("{c} is deprecated.{}", if string.is_empty() { String::new() } else { format!(" {string}") });
            }
            Some(BufferedNotice {
                key: sha1_hex(&string),
                is_called_from_supported_code: trace.file.as_deref().is_some_and(|f| !f.is_empty() && Self::file_is_in_supported_module(f)),
                message: string,
                called_with_notice_suppression: suppressed,
            })
        };
        if let Some(d) = data {
            if !with(|s| s.buffer.iter().any(|b| b.key == d.key)) {
                with(|s| s.buffer.push(d));
                if !with(|s| s.have_set_shutdown_function) && Self::is_enabled() {
                    with(|s| s.have_set_shutdown_function = true);
                }
            }
        }
        with(|s| s.inside_notice = false);
    }

    /// noticeWithNoReplacment()
    pub fn notice_with_no_replacement(at_version: &str, message: &str, scope: i64, trace: &Trace) {
        let message = if message.is_empty() { "Will be removed without equivalent functionality to replace it in a future major release." } else { message };
        Self::with_suppressed_notice(|| Self::notice(at_version, message, scope, trace));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn var_as_boolean_like_php() {
        assert!(var_as_boolean(Some(PhpValue::str("ON"))));
        assert!(!var_as_boolean(Some(PhpValue::str("off"))));
        assert!(var_as_boolean(Some(PhpValue::str("yes"))));
        assert!(!var_as_boolean(Some(PhpValue::str(""))));
        assert!(!var_as_boolean(None));
    }

    #[test]
    fn config_scope_is_buffered_once_and_suppression_is_recorded() {
        Deprecation::notice("1.0", "Config x is deprecated", SCOPE_CONFIG, &Trace::default());
        Deprecation::notice("1.0", "Config x is deprecated", SCOPE_CONFIG, &Trace::default());
        Deprecation::notice_with_no_replacement("1.0", "", SCOPE_CONFIG, &Trace::default());
        let b = Deprecation::buffer();
        assert_eq!(b.len(), 2);
        assert_eq!(b[0].key, sha1_hex("Config x is deprecated"));
        assert!(!b[0].called_with_notice_suppression);
        assert_eq!(b[1].message, "Will be removed without equivalent functionality to replace it in a future major release.");
        assert!(b[1].called_with_notice_suppression);
    }
}
