//! SilverStripe\PolyExecution\HttpRequestInput – the input of a PolyCommand run over HTTP: its options
//! come from the request variables

use super::poly_output::Verbosity;
use crate::cli::console::{Input, InputOption, OptionMode};
use crate::control::request::HttpRequest;

/// `HttpRequestInput`: command input built from the variables of an HTTP request.
pub struct HttpRequestInput {
    /// The bound input (options from the request variables).
    pub input: Input,
}

impl HttpRequestInput {
    /// HttpRequestInput::__construct(): quiet, verbose, flush and the command's options
    pub fn create(request: &HttpRequest, command_options: &[InputOption]) -> HttpRequestInput {
        let mut definition = vec![
            InputOption::new("quiet", None, OptionMode::None, "Do not output any message"),
            InputOption::new(
                "verbose",
                None,
                OptionMode::Optional,
                "Increase the verbosity of messages: 1 for normal output, 2 for more verbose output and 3 for debug",
            ),
            InputOption::new("flush", None, OptionMode::None, "Flush the cache before running the command"),
        ];
        definition.extend(command_options.iter().cloned());
        HttpRequestInput { input: Self::get_option_values_from_request(request, &definition) }
    }

    /// HttpRequestInput::getVerbosity()
    pub fn get_verbosity(&self) -> Verbosity {
        if self.input.get_option("quiet") {
            return Verbosity::Quiet;
        }
        match self.input.get_option_value("verbose").as_deref() {
            Some("1") => Verbosity::Verbose,
            Some("2") => Verbosity::VeryVerbose,
            Some("3") => Verbosity::Debug,
            _ => Verbosity::Normal,
        }
    }

    /// HttpRequestInput::getOptionValuesFromRequest()
    fn get_option_values_from_request(request: &HttpRequest, definition: &[InputOption]) -> Input {
        let mut input = Input::default();
        for option in definition {
            let mut candidates = vec![option.name.to_string()];
            if let Some(s) = option.shortcut {
                candidates.extend(s.split('|').map(str::to_string));
            }
            // the last candidate wins, even when it is not set
            let mut value = None;
            for c in &candidates {
                value = request.request_var(c);
            }
            if value.is_none() {
                value = match (&option.mode, &option.default) {
                    // a negatable option's default is a bool
                    (OptionMode::Negatable | OptionMode::None, Some(d)) => Some(if !d.is_empty() && d != "0" { "1".into() } else { String::new() }),
                    (_, Some(d)) => Some(d.clone()),
                    _ => None,
                };
            }
            if value.is_none() && option.is_value_required() {
                continue;
            }
            if value.is_some() || option.accept_value() {
                let value = if !option.accept_value() {
                    // filter_var($value, FILTER_VALIDATE_BOOL, FILTER_NULL_ON_FAILURE) ?? true
                    let b = match value.as_deref().map(|v| v.trim().to_ascii_lowercase()) {
                        Some(v) if ["0", "false", "off", "no", ""].contains(&v.as_str()) => false,
                        _ => true,
                    };
                    Some(if b { "1".to_string() } else { "0".to_string() })
                } else {
                    value
                };
                input.options.push((option.name.to_string(), value));
            }
        }
        input
    }
}
