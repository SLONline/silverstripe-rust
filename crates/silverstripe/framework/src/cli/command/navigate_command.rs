//! SilverStripe\Cli\Command\NavigateCommand – `sake navigate <path> [get-vars…]`: the response body of a
//! simulated HTTP request. The application that handles the request (HTTPApplication over the booted
//! kernel) is registered by the binary.

use std::cell::RefCell;

use crate::cli::console::ConsoleOutput;
use crate::control::cli_request_builder::CLIRequestBuilder;
use crate::control::request::HttpRequest;
use crate::control::Response;
use crate::poly_execution::poly_output::Verbosity;

/// Command::SUCCESS, FAILURE, INVALID
pub const SUCCESS: i32 = 0;
/// `Command::FAILURE`
pub const FAILURE: i32 = 1;
/// `Command::INVALID`
pub const INVALID: i32 = 2;

type Handler = Box<dyn Fn(&HttpRequest) -> Response>;

thread_local! {
    static APP: RefCell<Option<Handler>> = const { RefCell::new(None) };
}

/// `NavigateCommand`: `sake navigate`, prints the response body of a simulated HTTP request.
pub struct NavigateCommand;

impl NavigateCommand {
    /// `new HTTPApplication(Injector::inst()->get(Kernel::class))`: what handles the request
    pub fn set_application(handler: Handler) {
        APP.with(|a| *a.borrow_mut() = Some(handler));
    }

    /// execute()
    pub fn execute(path: &str, get_vars: &[String], base_url: Option<&str>, host: &str, out: &ConsoleOutput) -> i32 {
        let request = CLIRequestBuilder::create_from_input(path, get_vars, base_url, host);
        let Some(response) = APP.with(|a| a.borrow().as_ref().map(|h| h(&request))) else {
            return FAILURE;
        };
        // Handle request and output response body
        out.write_raw(&response.body);
        out.write_raw("\n");
        // Transform HTTP status code into sensible exit code
        let code = response.status;
        if out.verbosity >= Verbosity::Verbose {
            out.writeln(&format!("<options=bold>RESPONSE STATUS CODE WAS {code}</>"));
        }
        match code {
            200..=399 => SUCCESS,
            400..=499 => INVALID,
            _ => FAILURE,
        }
    }
}
