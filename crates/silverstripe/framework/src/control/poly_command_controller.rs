//! SilverStripe\Control\PolyCommandController – a PolyCommand on a Director rule: its `index` action
//! runs the command with the request's options and returns the HTML output, the exit code as status

use super::controller::{ControllerState, ControllerTrait};
use super::director::Director;
use super::http_request::HTTPRequest;
use super::http_response_exception::HTTPResponseException;
use super::request::HttpRequest;
use super::request_handler::{ActionError, HandlerResult, MethodInfo, RequestHandler, RequestHandlerState};
use crate::orm::DataStore;
use crate::php_serialize::PhpValue;
use crate::poly_execution::http_request_input::HttpRequestInput;
use crate::poly_execution::poly_command::PolyCommand;
use crate::poly_execution::poly_output::{Format, PolyOutput};

/// PHP class name of `PolyCommandController`.
pub const CLASS: &str = "SilverStripe\\Control\\PolyCommandController";

/// Symfony Command::SUCCESS / FAILURE / INVALID
const SUCCESS: i32 = 0;
const FAILURE: i32 = 1;
const INVALID: i32 = 2;

/// `SilverStripe\Control\PolyCommandController`: runs a PolyCommand through a Director rule.
pub struct PolyCommandController<'a> {
    state: RequestHandlerState,
    controller: ControllerState,
    command: Box<dyn PolyCommand + 'a>,
    /// the database the command runs on
    store: &'a DataStore,
    /// Permission::check() for the current member (PolyCommand::canRunInBrowser())
    check: Box<dyn Fn(&[&str]) -> bool + 'a>,
    /// the httpError() thrown by init()
    init_error: Option<HTTPResponseException>,
}

/// The request as the server's raw request (what HttpRequestInput reads)
fn raw_request_of(request: &HTTPRequest) -> HttpRequest {
    let query = super::http_build_query(request.get_vars());
    let post = super::http_build_query(request.post_vars());
    let mut headers: Vec<(String, String)> = request.get_headers().to_vec();
    if !post.is_empty() {
        headers.retain(|(k, _)| k != "content-type");
        headers.push(("content-type".into(), "application/x-www-form-urlencoded".into()));
    }
    HttpRequest {
        method: request.http_method().to_string(),
        path: format!("/{}", request.get_url(false)),
        query: (!query.is_empty()).then_some(query),
        host: request.get_header("host").unwrap_or("").to_string(),
        headers,
        body: post.into_bytes(),
        ip: request.get_ip().unwrap_or("").to_string(),
        scheme: request.get_scheme().to_string(),
    }
}

impl<'a> PolyCommandController<'a> {
    /// __construct(PolyCommand $polyCommand)
    pub fn new(command: Box<dyn PolyCommand + 'a>, store: &'a DataStore, check: Box<dyn Fn(&[&str]) -> bool + 'a>) -> Self {
        PolyCommandController { state: RequestHandlerState::default(), controller: ControllerState::default(), command, store, check, init_error: None }
    }

    /// index(HTTPRequest $request)
    pub fn index(&mut self, request: &HTTPRequest) -> super::http_response::HTTPResponse {
        let input = HttpRequestInput::create(&raw_request_of(request), &self.command.get_options());
        // BufferedOutput
        let mut output = PolyOutput::new(Format::Html, input.get_verbosity(), true);
        let (exit_code, buffer) = crate::orm::db::capture(|| self.command.run(self.store, &input.input, &mut output));
        let response = self.get_response_mut();
        response.set_body(Some(&buffer));
        let response_code = match exit_code {
            SUCCESS => 200,
            FAILURE => 500,
            INVALID => 400,
            // If someone's using an unexpected exit code, we shouldn't guess what they meant,
            // just assume they intentionally set it to something meaningful.
            code => code,
        };
        let _ = response.set_status_code(u16::try_from(response_code).unwrap_or(500), None);
        self.get_response().clone()
    }
}

impl RequestHandler for PolyCommandController<'_> {
    fn set_request(&mut self, request: HTTPRequest) {
        super::controller::overrides::set_request(self, request)
    }

    /// Controller::handleRequest(): an exception of init() leaves it at once
    fn handle_request(&mut self, request: &mut HTTPRequest) -> Result<HandlerResult, HTTPResponseException> {
        self.before_handle_request(request);
        if let Some(e) = self.init_error.take() {
            self.after_handle_request();
            return Err(e);
        }
        if !self.get_response().is_finished() {
            let response = super::request_handler::parent::handle_request(self, request)?;
            self.prepare_response(response);
        }
        self.after_handle_request();
        Ok(HandlerResult::Response(self.get_response().clone()))
    }

    fn handle_action(&mut self, request: &mut HTTPRequest, action: &str) -> Result<HandlerResult, ActionError> {
        super::controller::overrides::handle_action(self, request, action)
    }

    fn has_action(&self, action: &str) -> Result<bool, String> {
        super::controller::overrides::has_action(self, action)
    }

    fn defining_class_for_action(&self, action: &str) -> Option<String> {
        super::controller::overrides::defining_class_for_action(self, action)
    }

    fn redirect(&mut self, url: &str, code: u16) -> super::http_response::HTTPResponse {
        super::controller::overrides::redirect(self, url, code)
    }

    fn class_name(&self) -> String {
        CLASS.into()
    }

    fn state(&self) -> &RequestHandlerState {
        &self.state
    }

    fn state_mut(&mut self) -> &mut RequestHandlerState {
        &mut self.state
    }

    fn method_lookup(&self, name: &str) -> Vec<MethodInfo> {
        match name.to_lowercase().as_str() {
            "index" => vec![MethodInfo { public: true, extension: false, declaring_class: CLASS.into() }],
            _ => vec![],
        }
    }

    fn call_action(&mut self, action: &str, request: &mut HTTPRequest) -> Result<HandlerResult, ActionError> {
        match action.to_lowercase().as_str() {
            "index" => {
                let request = request.clone();
                Ok(HandlerResult::Response(self.index(&request)))
            }
            _ => Ok(HandlerResult::Value(String::new())),
        }
    }

    fn permission_check(&self, code: &str) -> bool {
        (self.check)(&[code])
    }
}

impl ControllerTrait for PolyCommandController<'_> {
    fn controller(&self) -> &ControllerState {
        &self.controller
    }

    fn controller_mut(&mut self) -> &mut ControllerState {
        &mut self.controller
    }

    /// init(): 404 unless the command can run in the browser
    fn init(&mut self) {
        self.controller_mut().base_init_called = true;
        if !self.command.can_run_in_browser_for(Director::is_dev(), &*self.check) {
            self.init_error = Some(self.http_error(404, None));
        }
    }

    fn has_template(&self, _templates: &[String]) -> bool {
        false
    }

    fn process_viewer(&mut self, _templates: &[String], _customised: Option<PhpValue>) -> String {
        String::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::console::Input;

    struct Hello(bool, i32);

    impl PolyCommand for Hello {
        fn get_name(&self) -> String {
            "hello".into()
        }
        fn get_description(&self) -> String {
            String::new()
        }
        fn get_title(&self) -> String {
            "Hello".into()
        }
        fn can_run_in_browser(&self) -> bool {
            self.0
        }
        fn permissions_for_browser_execution(&self) -> Vec<&'static str> {
            vec!["ADMIN"]
        }
        fn run(&self, _ds: &DataStore, _input: &Input, output: &mut PolyOutput) -> i32 {
            output.writeln(&["hi"]);
            self.1
        }
    }

    #[test]
    #[ignore]
    fn runs_the_command() {
        // needs a database connection for the DataStore (SS_DATABASE_NAME)
        let name = std::env::var("SS_DATABASE_NAME").unwrap_or_else(|_| "ss_rust_test".into());
        let cfg = crate::orm::DbConfig { host: "127.0.0.1".into(), port: 3306, user: "root".into(), pass: "root".into(), name };
        let store = DataStore::new(crate::orm::pool(&cfg, 2).get_conn().unwrap(), std::path::PathBuf::new());
        let mut c = PolyCommandController::new(Box::new(Hello(true, FAILURE)), &store, Box::new(|_| true));
        let mut req = HTTPRequest::new("GET", "", PhpValue::arr(), PhpValue::arr(), None);
        match c.handle_request(&mut req) {
            Ok(HandlerResult::Response(r)) => {
                assert_eq!(r.get_status_code(), 500);
                assert!(r.get_body().unwrap().contains("hi"));
            }
            other => panic!("{other:?}"),
        }
    }
}
