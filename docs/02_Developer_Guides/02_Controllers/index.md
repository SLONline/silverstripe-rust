# Controllers

Routing, requests and responses are ported in `framework::control`: `Director` (rules from the `Director.rules`
YAML config), `HTTPRequest`, `HTTPResponse`, `RequestHandler` and `Controller` with `url_handlers` and
`allowed_actions`, middlewares (`framework::control::middleware`), `Session` and cookies. Pages are routed by
`cms::controllers::model_as_controller` and `root_url_controller` and rendered by `content_controller`, as in
PHP.

The HTTP server itself is in `app/src/main.rs` (axum on tokio). Every request runs on a blocking thread with its
own `DataStore`; static files under `public/` are served directly.

Official counterpart: [Controllers](https://docs.silverstripe.org/en/6/developer_guides/controllers/).

## Differences

- A project's own controllers (`PageController` subclasses, custom routes) have to be written in Rust; see
  [Porting project code](../../03_Upgrading/02_Porting_project_code.md).
