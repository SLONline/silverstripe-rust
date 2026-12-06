//! SilverStripe\Dev\TaskRunner – the registered build tasks (`dev/tasks`, `sake tasks`). Modules
//! register their BuildTask subclasses (ClassInfo::subclassesFor(BuildTask::class)) with register().

use std::sync::Mutex;

use super::build_task::{task_name, BuildTask};
use crate::core::class_info::ClassInfo;

/// Creates a registered BuildTask
pub type TaskFactory = fn() -> Box<dyn BuildTask>;

static TASKS: Mutex<Vec<TaskFactory>> = Mutex::new(vec![]);

/// `TaskRunner`: the `dev/tasks` controller and the task registry
pub struct TaskRunner;

impl TaskRunner {
    /// a BuildTask subclass of an installed module
    pub fn register(factory: TaskFactory) {
        let mut t = TASKS.lock().unwrap();
        if !t.iter().any(|f| *f as usize == factory as usize) {
            t.push(factory);
        }
    }

    /// TaskRunner::getTaskList(): name => task of the enabled tasks
    pub fn get_task_list() -> Vec<(String, Box<dyn BuildTask>)> {
        let factories = TASKS.lock().unwrap().clone();
        let mut tasks: Vec<Box<dyn BuildTask>> = factories.into_iter().map(|f| f()).filter(|t| Self::task_enabled(t.as_ref())).collect();
        // ClassInfo::subclassesFor(BuildTask::class, false): the class manifest's order
        let order: Vec<String> = ClassInfo::subclasses_for("SilverStripe\\Dev\\BuildTask", false).into_iter().map(|c| c.to_lowercase()).collect();
        tasks.sort_by_key(|t| order.iter().position(|c| *c == t.class_name().to_lowercase()).unwrap_or(usize::MAX));
        tasks.into_iter().map(|t| (task_name(t.as_ref()), t)).collect()
    }

    /// TaskRunner::taskEnabled(): enabled (and, in the CLI, DevelopmentAdmin.allow_all_cli)
    fn task_enabled(task: &dyn BuildTask) -> bool {
        task.is_enabled()
    }
}

// ---------------------------------------------------------------- HTTP (dev/tasks)

use std::rc::Rc;

use super::development_admin::options_for_template;
use super::dev_request::{html_response, DevRequest, DevResult};
use crate::array_data::ArrayData;
use crate::control::join_links;
use crate::orm::db;
use crate::poly_execution::html_output_formatter::HtmlOutputFormatter;
use crate::poly_execution::http_request_input::HttpRequestInput;
use crate::poly_execution::poly_output::{Format, PolyOutput};
use crate::view::dbfield::{nl2br, raw2xml};
use crate::view::value::Value;

/// The PHP class name
pub const TASK_RUNNER_CLASS: &str = "SilverStripe\\Dev\\TaskRunner";

/// TaskRunner.init_permissions
const INIT_PERMISSIONS: &[&str] = &["ADMIN", "ALL_DEV_ADMIN", "BUILDTASK_CAN_RUN"];

/// TaskRunner.css
const CSS: &[&str] = &["silverstripe/framework:client/styles/task-runner.css"];

impl TaskRunner {
    /// TaskRunner::canViewAllTasks()
    pub fn can_view_all_tasks(ctx: &DevRequest) -> bool {
        ctx.is_dev() || ctx.check(INIT_PERMISSIONS)
    }

    /// TaskRunner::canInit()
    pub fn can_init(ctx: &DevRequest) -> bool {
        Self::can_view_all_tasks(ctx) || !Self::get_http_task_list(ctx).is_empty()
    }

    /// TaskRunner::getTaskList() over HTTP: taskEnabled() also asks canViewAllTasks()
    fn get_http_task_list(ctx: &DevRequest) -> Vec<Box<dyn BuildTask>> {
        if !Self::can_view_all_tasks(ctx) {
            return vec![];
        }
        Self::get_task_list().into_iter().map(|(_, t)| t).collect()
    }

    /// TaskRunner::getTasks(): the tasks that can run in the browser
    fn get_tasks(ctx: &DevRequest) -> Vec<Box<dyn BuildTask>> {
        let check = |codes: &[&str]| ctx.check(codes);
        Self::get_http_task_list(ctx).into_iter().filter(|t| t.can_run_in_browser_for(ctx.is_dev(), &check)).collect()
    }

    /// url_handlers: '' => index, '$TaskName' => runTask (after init())
    pub fn handle(&self, ctx: &mut DevRequest, rest: &str) -> DevResult {
        if !Self::can_init(ctx) {
            return DevResult::PermissionFailure;
        }
        let name = rest.split('/').next().unwrap_or("");
        if name.is_empty() || name == "index" {
            return DevResult::Response(html_response(self.index(ctx)));
        }
        let task_name = crate::control::urldecode(name);
        let ((), body) = db::capture(|| self.run_task(ctx, &task_name));
        DevResult::Response(html_response(body))
    }

    /// TaskRunner::index()
    pub fn index(&self, ctx: &DevRequest) -> String {
        let base_url = ctx.absolute_base_url();
        let formatter = HtmlOutputFormatter::create();
        let list: Vec<Value> = Self::get_tasks(ctx)
            .iter()
            .map(|task| {
                ArrayData::new([
                    ("TaskLink", Value::text(join_links(&[&base_url, "dev/tasks/", task.command_name()]))),
                    ("Title", Value::text(task.get_title())),
                    ("Description", Value::html(formatter.format(&task.get_description()))),
                    ("Parameters", options_for_template(task.as_ref())),
                    ("Help", Value::html(nl2br(&formatter.format(&task.get_help())))),
                ])
                .value()
            })
            .collect();
        let renderer = ctx.debug_view();
        let header = Self::add_css_to_header(ctx, renderer.render_header());
        let data = ArrayData::new([
            ("Tasks", Value::List(Rc::new(list))),
            ("Header", Value::html(header)),
            ("Footer", Value::html(renderer.render_footer())),
            ("Info", Value::html(renderer.render_info("SilverStripe Development Tools: Tasks", &base_url, None))),
        ]);
        ctx.render_with(TASK_RUNNER_CLASS, data.value())
    }

    /// TaskRunner::runTask()
    fn run_task(&self, ctx: &DevRequest, name: &str) {
        let message = |content: &str| db::echo(&format!("<p>{content}</p>"));
        let check = |codes: &[&str]| ctx.check(codes);
        for task in Self::get_tasks(ctx) {
            if task.command_name() == name {
                if !task.is_enabled() || !Self::can_view_all_tasks(ctx) || !task.can_run_in_browser_for(ctx.is_dev(), &check) {
                    message("The task is disabled or you do not have sufficient permission to run it");
                    return;
                }
                let input = HttpRequestInput::create(ctx.req, &task.get_options());
                let mut output = PolyOutput::new(Format::Html, input.get_verbosity(), true);
                task.run(ctx.store, &input.input, &mut output);
                return;
            }
        }
        message(&format!(
            "The build task \"{}\" could not be found, is disabled or you do not have sufficient permission to run it",
            raw2xml(name)
        ));
    }

    /// TaskRunner::addCssToHeader()
    fn add_css_to_header(ctx: &DevRequest, header: String) -> String {
        let mut header = header;
        for include in CSS {
            let path = ctx.engine.module_resource_url(include);
            let element = format!("<link rel=\"stylesheet\" type=\"text/css\" href=\"{path}\" />");
            header = header.replace("</head>", &format!("{element}</head>"));
        }
        header
    }
}
