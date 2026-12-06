# Execution pipeline

1. **Start-up** (`app/src/main.rs`): the project folder and `.env` are loaded, the modules register their
   classes, extensions, controllers and tasks, and the config and class manifests are built (or read from the
   cache).
2. **HTTP** (axum on tokio): each request is moved to a blocking thread; files under `public/` are served
   directly, everything else goes to the framework.
3. **Kernel and application** (`framework::core::core_kernel`, `framework::control::http_application`): a
   `DataStore` with its own database connection is created, `?flush` is handled, and the middlewares run
   (`framework::control::middleware`: allowed hosts, trusted proxies, session, authentication, confirmation,
   HTTP cache control, …).
4. **Routing** (`framework::control::director`): the `Director.rules` decide the controller; pages go through
   `ModelAsController` to the page's controller.
5. **Controller and template**: the action renders a template through `SSViewer`; `Requirements` inject CSS and
   JavaScript; the response is returned with the same headers as PHP.

Official counterpart: [Execution pipeline](https://docs.silverstripe.org/en/6/developer_guides/execution_pipeline/).
