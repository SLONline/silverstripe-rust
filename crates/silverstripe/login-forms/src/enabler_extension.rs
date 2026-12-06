//! `SilverStripe\LoginForms\EnablerExtension` – an Extension of Security: replaces the SSViewer theme list with `login_themes` for the
//! Security actions related to logging in and credential management, so they always show the CMS-like
//! interface; `excluded_actions` keep the site themes. Adds ContentLocale and darkModeIsEnabled to the
//! Security template scope.

use framework::forms::date_field::convert_rfc1766;
use framework::security::login::{self, SecurityExtension, ALLOWED_ACTIONS};
use framework::view::value::Value;

/// The PHP class name of the extension.
pub const CLASS: &str = "SilverStripe\\LoginForms\\EnablerExtension";

/// EnablerExtension.login_themes (_config/theme.yml)
pub const LOGIN_THEMES: &[&str] = &["$public", "silverstripe/login-forms:login-forms", "$default"];

/// EnablerExtension.excluded_actions
pub const EXCLUDED_ACTIONS: &[&str] = &["index", "ping"];

/// EnablerExtension.enable_dark_mode (merged into Security config)
pub const ENABLE_DARK_MODE: bool = true;

/// The `EnablerExtension` applied to the Security controller.
pub struct EnablerExtension;

/// The extension instance registered with Security.
pub static INSTANCE: EnablerExtension = EnablerExtension;

impl EnablerExtension {
    /// beforeCallActionHandler(): the theme actions are Security.allowed_actions minus excluded_actions
    /// (compared in lower case: routes are case-insensitive)
    pub fn before_call_action_handler(&self, action: &str) -> Option<&'static [&'static str]> {
        let action = action.to_lowercase();
        let excluded: Vec<String> = EXCLUDED_ACTIONS.iter().map(|a| a.to_lowercase()).collect();
        let theme_actions: Vec<String> =
            ALLOWED_ACTIONS.iter().map(|a| a.to_lowercase()).filter(|a| !excluded.contains(a)).collect();
        theme_actions.contains(&action).then_some(LOGIN_THEMES)
    }

    /// ContentLocale(): the RFC1766 form of i18n::get_locale(), e.g. 'fr-CA'
    pub fn content_locale(&self, locale: &str) -> String {
        convert_rfc1766(locale)
    }

    /// darkModeIsEnabled(): Security.enable_dark_mode
    pub fn dark_mode_is_enabled(&self) -> bool {
        ENABLE_DARK_MODE
    }

    /// The directories of the `vendor/module:theme` entries of login_themes ('$public' and '$default'
    /// are the engine's own sets)
    pub fn login_theme_dirs() -> Vec<String> {
        LOGIN_THEMES
            .iter()
            .filter(|t| !t.starts_with('$'))
            .map(|t| match t.split_once(':') {
                Some((module, theme)) => format!("vendor/{module}/themes/{theme}"),
                None => format!("themes/{t}"),
            })
            .collect()
    }
}

impl SecurityExtension for EnablerExtension {
    fn before_call_action_handler(&self, action: &str) -> Option<&'static [&'static str]> {
        EnablerExtension::before_call_action_handler(self, action)
    }

    fn lookup(&self, name: &str, locale: &str) -> Option<Value> {
        match name {
            "contentlocale" => Some(Value::text(self.content_locale(locale))),
            "darkmodeisenabled" => Some(Value::Bool(self.dark_mode_is_enabled())),
            _ => None,
        }
    }
}

/// Security.extensions += EnablerExtension
pub fn register() {
    login::add_extension(&INSTANCE);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theme_actions() {
        let e = EnablerExtension;
        for a in ["login", "LostPassword", "changepassword", "logout", "basicauthlogin"] {
            assert_eq!(e.before_call_action_handler(a), Some(LOGIN_THEMES));
        }
        for a in ["index", "ping", "Ping", "unknown"] {
            assert_eq!(e.before_call_action_handler(a), None);
        }
        assert_eq!(e.content_locale("fr_CA"), "fr-CA");
        assert_eq!(EnablerExtension::login_theme_dirs(), vec!["vendor/silverstripe/login-forms/themes/login-forms"]);
    }
}
