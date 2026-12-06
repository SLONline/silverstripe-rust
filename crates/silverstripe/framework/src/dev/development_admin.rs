//! SilverStripe\Dev\DevelopmentAdmin – `dev/*`: the DevCommands of `DevelopmentAdmin.commands`
//! (framework/_config/dev.yml)

use super::command::config_audit::ConfigAudit;
use super::command::config_dump::ConfigDump;
use super::command::db_build::DbBuild;
use super::command::db_cleanup::DbCleanup;
use super::command::db_defaults::DbDefaults;
use super::command::generate_secure_token::GenerateSecureToken;
use crate::poly_execution::poly_command::PolyCommand;

/// `DevelopmentAdmin`: the `dev` controller and its commands
pub struct DevelopmentAdmin {
    /// the database sake created before the build (DbBuild::doBuild() "Creating database")
    pub created_database: Option<String>,
}

impl DevelopmentAdmin {
    /// DevelopmentAdmin::getCommands(): 'dev/' . $name => command, in config order
    pub fn get_commands(&self) -> Vec<(String, Box<dyn PolyCommand>)> {
        vec![
            ("dev/build".into(), Box::new(DbBuild { created_database: self.created_database.clone() }) as Box<dyn PolyCommand>),
            ("dev/build/cleanup".into(), Box::new(DbCleanup)),
            ("dev/build/defaults".into(), Box::new(DbDefaults)),
            ("dev/config".into(), Box::new(ConfigDump)),
            ("dev/config/audit".into(), Box::new(ConfigAudit)),
            ("dev/generatesecuretoken".into(), Box::new(GenerateSecureToken)),
        ]
    }
}

// ---------------------------------------------------------------- HTTP (dev/*)

use std::rc::Rc;

use super::debug_view::DebugView;
use super::dev_confirmation_controller::DevConfirmationController;
use super::dev_request::{html_response, DbString, DevRequest, DevResult};
use super::task_runner::TaskRunner;
use crate::array_data::ArrayData;
use crate::orm::db;
use crate::poly_execution::html_output_formatter::HtmlOutputFormatter;
use crate::poly_execution::http_request_input::HttpRequestInput;
use crate::poly_execution::poly_output::{Format, PolyOutput};
use crate::view::dbfield::nl2br;
use crate::view::value::Value;

/// The PHP class name
pub const DEVELOPMENT_ADMIN_CLASS: &str = "SilverStripe\\Dev\\DevelopmentAdmin";

/// What a registered route of DevelopmentAdmin runs
pub enum RouteTarget {
    /// a DevCommand of `DevelopmentAdmin.commands`
    Command(Box<dyn PolyCommand>),
    /// `DevelopmentAdmin.controllers.tasks`
    TaskRunner,
    /// `DevelopmentAdmin.controllers.confirm` (skipLink)
    Confirm,
}

/// An entry of DevelopmentAdmin::getRegisteredRoutes()
pub struct Route {
    /// the URL path (e.g. `dev/build`)
    pub path: String,
    /// what the route runs
    pub target: RouteTarget,
    /// the controller's `description`
    pub description: Option<&'static str>,
    /// `skipLink`: the route is not listed on the `dev` page
    pub skip_link: bool,
}

impl Route {
    fn is_request_handler(&self) -> bool {
        !matches!(self.target, RouteTarget::Command(_))
    }
}

impl DevelopmentAdmin {
    /// DevelopmentAdmin::canViewAll()
    pub fn can_view_all(ctx: &DevRequest) -> bool {
        // If dev/build was requested, we must defer to DbBuild permission checks explicitly
        if ctx.url().trim_end_matches('/') == "dev/build" {
            return false;
        }
        ctx.is_dev() || ctx.check(&["ADMIN", "ALL_DEV_ADMIN"])
    }

    /// DevelopmentAdmin::getRegisteredRoutes(): the commands and controllers the member may use, by path
    pub fn get_registered_routes(&self, ctx: &DevRequest) -> Vec<Route> {
        self.get_registered_routes_for(ctx, Self::can_view_all(ctx))
    }

    /// DevelopmentAdmin::singleton()->getLinks() (DevelopmentAdminConfirmationMiddleware::hasAccess()): the
    /// singleton's request is a NullHTTPRequest, so canViewAll() does not see the URL
    pub fn get_singleton_link_paths(&self, ctx: &DevRequest) -> Vec<String> {
        let can_view_all = ctx.is_dev() || ctx.check(&["ADMIN", "ALL_DEV_ADMIN"]);
        self.get_registered_routes_for(ctx, can_view_all).into_iter().filter(|r| !r.skip_link).map(|r| r.path).collect()
    }

    fn get_registered_routes_for(&self, ctx: &DevRequest, can_view_all: bool) -> Vec<Route> {
        let check = |codes: &[&str]| ctx.check(codes);
        let mut items: Vec<Route> = vec![];
        for (path, command) in self.get_commands() {
            if !can_view_all && !command.can_run_in_browser_for(ctx.is_dev(), &check) {
                continue;
            }
            items.push(Route { path, target: RouteTarget::Command(command), description: None, skip_link: false });
        }
        // controllers: tasks (TaskRunner::canInit()), confirm (no canInit())
        if can_view_all || TaskRunner::can_init(ctx) {
            items.push(Route { path: "dev/tasks".into(), target: RouteTarget::TaskRunner, description: Some("See a list of build tasks to run"), skip_link: false });
        }
        if can_view_all {
            items.push(Route { path: "dev/confirm".into(), target: RouteTarget::Confirm, description: None, skip_link: true });
        }
        // ksort()
        items.sort_by(|a, b| a.path.cmp(&b.path));
        items
    }

    /// DevelopmentAdmin::getLinks(): the routes without skipLink
    pub fn get_links(&self, ctx: &DevRequest) -> Vec<Route> {
        self.get_registered_routes(ctx).into_iter().filter(|r| !r.skip_link).collect()
    }

    /// DevelopmentAdmin::init() before Versioned::set_stage(DRAFT) (the caller's, on the store): false =
    /// Security::permissionFailure()
    pub fn init(&self, ctx: &DevRequest) -> bool {
        Self::can_view_all(ctx) || !self.get_links(ctx).is_empty()
    }

    /// Director rule `dev` => DevelopmentAdmin after init(): index or runRegisteredAction
    pub fn handle(&self, ctx: &mut DevRequest) -> DevResult {
        let url = ctx.url();
        let rest = url.strip_prefix("dev").unwrap_or("").trim_start_matches('/');
        // url_handlers: '' => index, '$Action' => runRegisteredAction
        if rest.is_empty() {
            return DevResult::Response(html_response(self.index(ctx)));
        }
        self.run_registered_action(ctx)
    }

    /// DevelopmentAdmin::index()
    pub fn index(&self, ctx: &DevRequest) -> String {
        let renderer = ctx.debug_view();
        let formatter = HtmlOutputFormatter::create();
        let list: Vec<Value> = self
            .get_links(ctx)
            .into_iter()
            .map(|route| {
                let (description, parameters, help) = match &route.target {
                    RouteTarget::Command(command) => (
                        Value::html(formatter.format(&command.get_description())),
                        options_for_template(command.as_ref()),
                        Value::html(nl2br(&formatter.format(&command.get_help()))),
                    ),
                    _ => (Value::text(route.description.unwrap_or("")), Value::Null, Value::Null),
                };
                ArrayData::new([
                    ("Description", description),
                    ("Link", Value::text(format!("/{}", route.path))),
                    ("Path", Value::text(route.path.as_str())),
                    ("Parameters", parameters),
                    ("Help", help),
                ])
                .value()
            })
            .collect();
        let data = ArrayData::new([
            ("ArrayLinks", Value::List(Rc::new(list))),
            ("Header", Value::html(renderer.render_header())),
            ("Footer", Value::html(renderer.render_footer())),
            ("Info", Value::html(renderer.render_info("SilverStripe Development Tools", &ctx.absolute_base_url(), None))),
        ]);
        ctx.render_with(DEVELOPMENT_ADMIN_CLASS, data.value())
    }

    /// DevelopmentAdmin::runRegisteredAction()
    pub fn run_registered_action(&self, ctx: &mut DevRequest) -> DevResult {
        let full_path = ctx.url();
        let routes = self.get_registered_routes(ctx);
        let mut found: Option<&Route> = None;
        // the whole URL is handled (a command matched in full shifts the rest of the request)
        let mut matched_all = false;
        if let Some(r) = routes.iter().find(|r| r.path == full_path) {
            found = Some(r);
            matched_all = true;
        }
        if found.is_none() {
            // a controller for a parent path; as in PHP, a command met on the way stays the match when
            // no controller is found
            let mut parts: Vec<&str> = full_path.split('/').collect();
            parts.pop();
            while !parts.is_empty() {
                let new_path = parts.join("/");
                if new_path == "dev" {
                    break;
                }
                found = routes.iter().find(|r| r.path == new_path);
                if found.is_some_and(Route::is_request_handler) {
                    break;
                }
                parts.pop();
            }
        }
        let Some(route) = found else {
            return DevResult::NotFound;
        };
        match &route.target {
            RouteTarget::TaskRunner => {
                let rest = full_path.strip_prefix(&route.path).unwrap_or("").trim_start_matches('/').to_string();
                TaskRunner.handle(ctx, &rest)
            }
            RouteTarget::Confirm => {
                let rest = full_path.strip_prefix(&route.path).unwrap_or("").trim_start_matches('/').to_string();
                DevConfirmationController.handle(ctx, &rest)
            }
            RouteTarget::Command(command) => {
                crate::control::http_cache_control_middleware::HTTPCacheControlMiddleware::take_forced_disabled();
                let body = Self::run_command(ctx, command.as_ref(), &ctx.debug_view());
                let forced = crate::control::http_cache_control_middleware::HTTPCacheControlMiddleware::take_forced_disabled();
                if matched_all {
                    let mut res = html_response(body);
                    if forced {
                        res.headers.retain(|h| h.0 != "etag");
                        for h in res.headers.iter_mut().filter(|h| h.0 == "cache-control") {
                            h.1 = "no-cache, no-store, must-revalidate".into();
                        }
                    }
                    DevResult::Response(res)
                } else {
                    // the rest of the URL is not handled: the output is followed by the 404 response
                    DevResult::NotFoundAfter(body)
                }
            }
        }
    }

    /// The command run of runRegisteredAction(): header, info, the command's output, footer
    fn run_command(ctx: &DevRequest, command: &dyn PolyCommand, renderer: &DebugView) -> String {
        let input = HttpRequestInput::create(ctx.req, &command.get_options());
        let mut output = PolyOutput::new(Format::Html, input.get_verbosity(), true);
        let header = [
            renderer.render_header(),
            renderer.render_info(&command.get_title(), &ctx.absolute_base_url(), None),
            "<div class=\"options\">".to_string(),
        ];
        let header: Vec<&str> = header.iter().map(String::as_str).collect();
        let ((), body) = db::capture(|| {
            output.write_for_html(&header, false);
            command.run(ctx.store, &input.input, &mut output);
            output.write_for_html(&["</div>", &renderer.render_footer()], false);
        });
        body
    }
}

/// PolyCommand::getOptionsForTemplate() as a template list (empty: false)
pub fn options_for_template(command: &dyn PolyCommand) -> Value {
    let options = command.get_options_for_template();
    if options.is_empty() {
        return Value::Null;
    }
    Value::List(Rc::new(
        options
            .into_iter()
            .map(|(name, description, default)| {
                ArrayData::new([
                    ("Name", Value::text(name)),
                    ("Description", Value::html(description)),
                    ("Default", default.map(|d| Value::Obj(Rc::new(DbString(d)))).unwrap_or(Value::Null)),
                ])
                .value()
            })
            .collect(),
    ))
}
