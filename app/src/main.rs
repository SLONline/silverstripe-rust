//! ss-rust – SilverStripe 6 frontend in Rust (read-only, Live stage).
//!
//! axum/tokio only at the edge; ORM + templates run synchronously in `spawn_blocking`.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::{HeaderValue, StatusCode};
use axum::response::Response;
use axum::Router;
use tower_http::services::ServeDir;

mod orm_cli;
mod connect_cli;
mod schema_cli;
mod page;
mod orm_test;

use cms::controller::AppConfig;
use framework::orm::DbConfig;

mod forms_cli;
mod dcf_cli;
mod embed_cli;
mod requirements_cli;
mod ssviewer_cli;
mod list_cli;
mod template_cli;
mod dbfield_orm_cli;
mod dbfield_class_cli;
mod search_context_cli;
mod filters_cli;
mod scaffolder_cli;
mod search_cli;
mod fixture_cli;
mod relation_validation_cli;

struct App {
    engine: framework::view::Engine,
    login_engine: framework::view::Engine,
    admin_engine: framework::view::Engine,
    rate_limiter: framework::control::rate_limit::RateLimiter,
    session_path: PathBuf,
    pool: mysql::Pool,
    cfg: AppConfig,
}

/// Minimal .env reader (SilverStripe EnvironmentLoader)
fn load_env(path: &Path) -> std::collections::HashMap<String, String> {
    use framework::core::environment::Environment;
    let mut m = std::collections::HashMap::new();
    // CoreKernel::bootPHP(): EnvironmentLoader::loadFile(BASE_PATH/.env); a variable already in the
    // process environment wins
    match framework::core::environment_loader::EnvironmentLoader::load_file(path, false) {
        Some(Ok(vars)) => {
            for (k, v) in vars {
                m.insert(k, v.to_php_string());
            }
        }
        Some(Err(e)) => panic!("{} at line {}", e.message, e.line),
        None => {}
    }
    for (k, v) in std::env::vars() {
        if k.starts_with("SS_") {
            Environment::set_env(&k, framework::php_serialize::PhpValue::Str(v.clone()));
            m.insert(k, v);
        }
    }
    m
}

/// VersionProvider::getModuleVersion('silverstripe/framework') -> "Silverstripe CMS 6.3"
fn generator(base: &Path) -> String {
    let mut generator = "Silverstripe CMS".to_string();
    if let Ok(s) = std::fs::read_to_string(base.join("vendor/composer/installed.json")) {
        if let Ok(j) = serde_json::from_str::<serde_json::Value>(&s) {
            let pkgs = j.get("packages").unwrap_or(&j);
            if let Some(arr) = pkgs.as_array() {
                for p in arr {
                    if p["name"] == "silverstripe/framework" {
                        let v = p["version"].as_str().unwrap_or("");
                        let parts: Vec<&str> = v.split('.').collect();
                        if parts.len() == 3 && parts.iter().all(|x| x.chars().all(|c| c.is_ascii_digit())) {
                            generator = format!("{generator} {}.{}", parts[0], parts[1]);
                        }
                    }
                }
            }
        }
    }
    generator
}

fn main() {
    // `ss-rust new <dir>`: composer create-project silverstripe/installer (no project needed yet)
    if std::env::args().nth(1).as_deref() == Some("new") {
        let args: Vec<String> = std::env::args().skip(2).collect();
        std::process::exit(installer::run_cli(&args));
    }
    if std::env::args().nth(1).as_deref() == Some("dbfield-orm") {
        let path = std::env::args().nth(2).expect("cases file");
        print!("{}", dbfield_orm_cli::run(&std::fs::read_to_string(path).expect("cases file")));
        return;
    }
    // module registration (Injector / Extension config of the installed modules)
    errorpage::register();
    page::register_orm();
    orm_test::register_orm();
    // CMS controllers in manifest order (ClassInfo::subclassesFor(AdminController::class))
    admin::register();
    reports::register();
    asset_admin::register();
    cms::register_admin();
    siteconfig::site_config_left_and_main::register();
    // silverstripe/htmleditor-tinymce: TinyMCEConfig as the HTMLEditorConfig ('cms' and the injector)
    htmleditor_tinymce::register();
    // silverstripe/htmleditor-tinymce _config/config.yml: LeftAndMain extra_requirements_*
    admin::left_and_main::add_extra_requirements(
        &["silverstripe/htmleditor-tinymce: client/dist/js/bundle.js"],
        &[],
        &["silverstripe/htmleditor-tinymce: client/lang"],
    );
    // silverstripe/session-manager _config/config.yml: LeftAndMain extra_requirements_*
    admin::left_and_main::add_extra_requirements(
        &["silverstripe/session-manager: client/dist/js/bundle.js"],
        &["silverstripe/session-manager: client/dist/styles/bundle.css"],
        &[],
    );
    versioned_admin::register();
    // app/_config/mimevalidator.yml: Injector Upload_Validator → MimeUploadValidator
    mimevalidator::mime_upload_validator::register();
    login_forms::enabler_extension::register();
    session_manager::register();
    // BuildTask subclasses of the installed modules (TaskRunner: sake tasks and dev/tasks)
    framework::dev::tasks::register();
    framework::session_manager::register_tasks();
    assets::register_tasks();
    reports::register_tasks();
    let base: PathBuf = framework::default_base_path();
    let base = base.canonicalize().expect("SS_BASE_PATH not found");
    let env = load_env(&base.join(".env"));
    let listen = std::env::var("LISTEN").unwrap_or_else(|_| "127.0.0.1:8081".into());
    let workers: usize = std::env::var("WORKERS").ok().and_then(|w| w.parse().ok()).unwrap_or(4);
    let blocking: usize = std::env::var("BLOCKING").ok().and_then(|w| w.parse().ok()).unwrap_or(32);

    let db = DbConfig {
        host: env.get("SS_DATABASE_SERVER").cloned().unwrap_or_else(|| "127.0.0.1".into()),
        port: env.get("SS_DATABASE_PORT").and_then(|p| p.parse().ok()).unwrap_or(3306),
        user: env.get("SS_DATABASE_USERNAME").cloned().unwrap_or_else(|| "root".into()),
        pass: env.get("SS_DATABASE_PASSWORD").cloned().unwrap_or_default(),
        name: env.get("SS_DATABASE_NAME").cloned().unwrap_or_default(),
    };
    // sake: DbBuild creates a missing database before anything connects to it
    // app/_config.php `FulltextSearchable::enable()` of a site with the site search (the reference site has none)
    if std::env::var("SS_FULLTEXT_SEARCHABLE").is_ok_and(|v| !v.is_empty() && v != "0") {
        framework::search::fulltext_searchable::enable_default().expect("FulltextSearchable::enable()");
    }
    let is_sake = std::env::args().nth(1).as_deref() == Some("sake");
    let sake_created_db = if is_sake { framework::cli::sake::Sake::ensure_database(&db) } else { None };

    // CoreKernel::__construct() + bootManifests(): the module manifest, sorted by module_priority
    // (ModuleResourceLoader's `vendor/module:path`, the `$default` theme set)
    framework::manifest::module_loader::ModuleLoader::inst().push_manifest(framework::manifest::module_manifest::ModuleManifest::new(&base.to_string_lossy()));
    framework::core::base_kernel::BaseKernel::sort_modules();
    // SSViewer.template_engine
    let template_engine: Arc<dyn framework::view::template_engine::TemplateEngine> = Arc::new(template_engine::SSTemplateEngine::default());
    // SSViewer.themes: [$public, startup-theme, $default]
    const THEMES: &[&str] = &["$public", "startup-theme", "$default"];
    let mut engine = framework::view::Engine::with_themes(base.clone(), THEMES, template_engine.clone());
    admin::admin_controller::set_frontend_themes(THEMES.iter().map(|t| t.to_string()).collect());
    // Security pages: EnablerExtension.login_themes = ['$public', 'silverstripe/login-forms:login-forms', '$default']
    let mut login_engine = framework::view::Engine::with_themes(base.clone(), login_forms::enabler_extension::LOGIN_THEMES, template_engine.clone());
    // CMS pages: LeftAndMain.admin_themes = ['silverstripe/admin:cms-forms', '$default']
    let mut admin_engine = framework::view::Engine::with_themes(base.clone(), &["silverstripe/admin:cms-forms", "$default"], template_engine);
    // i18n sources: Sources::getLangDirs() (modules in manifest order, then themes)
    let lang_dirs = framework::view::i18n::lang_dirs(&base, &["themes/startup-theme"]);
    engine.load_translations(&lang_dirs);
    login_engine.load_translations(&lang_dirs);
    admin_engine.load_translations(&framework::view::i18n::lang_dirs(&base, &[]));
    if std::env::args().nth(1).as_deref() == Some("connect-cases") {
        use framework::php_serialize::PhpValue;
        let s = |v: &str| PhpValue::Str(v.to_string());
        let config = vec![
            ("type".to_string(), s("MySQLDatabase")),
            ("server".to_string(), s(&db.host)),
            ("port".to_string(), PhpValue::Int(db.port as i64)),
            ("username".to_string(), s(&db.user)),
            ("password".to_string(), s(&db.pass)),
            ("database".to_string(), s(&db.name)),
        ];
        let mut script = String::new();
        std::io::Read::read_to_string(&mut std::io::stdin(), &mut script).expect("stdin");
        print!("{}", connect_cli::run(config, &script));
        return;
    }
    if std::env::args().nth(1).as_deref() == Some("list-cases") {
        let path = std::env::args().nth(2).expect("cases file");
        print!("{}", list_cli::run(&engine, &std::fs::read_to_string(path).expect("cases file")));
        return;
    }
    if std::env::args().nth(1).as_deref() == Some("dbfield-class") {
        let path = std::env::args().nth(2).expect("cases file");
        // getValue() of a DBPolymorphicForeignKey and IdColumn() read the database when there is one
        let ds = framework::orm::try_pool(&db, 2).and_then(|p| p.get_conn().ok()).map(|conn| framework::orm::DataStore::new(conn, base.clone()));
        print!("{}", dbfield_class_cli::run(&engine, ds.as_ref(), &std::fs::read_to_string(path).expect("cases file")));
        return;
    }
    if std::env::args().nth(1).as_deref() == Some("template-cases") {
        let path = std::env::args().nth(2).expect("cases file");
        // `$List(Class)` and the records in it read the database through the current store
        // no reading mode in a CLI script without a request: the base (draft) tables
        let ds = framework::orm::try_pool(&db, 2).and_then(|p| p.get_conn().ok()).map(|conn| {
            let ds = framework::orm::DataStore::new(conn, base.clone());
            ds.set_stage(framework::orm::Stage::Draft);
            ds
        });
        let _current = ds.as_ref().map(|ds| ds.enter());
        print!("{}", template_cli::run(&engine, &std::fs::read_to_string(path).expect("cases file")));
        return;
    }
    if std::env::args().nth(1).as_deref() == Some("filters-cases") {
        let path = std::env::args().nth(2).expect("cases file");
        let ds = framework::orm::pool(&db, 2).get_conn().ok().map(|conn| {
            // the CLI script reads the draft tables (Versioned::set_stage(DRAFT) in tools/filters-php.php)
            let ds = framework::orm::DataStore::new(conn, base.clone());
            ds.set_stage(framework::orm::Stage::Draft);
            ds
        });
        print!("{}", filters_cli::run(&std::fs::read_to_string(path).expect("cases file"), ds.as_ref()));
        return;
    }
    if std::env::args().nth(1).as_deref() == Some("search-context") {
        let path = std::env::args().nth(2).expect("cases file");
        let conn = framework::orm::pool(&db, 2).get_conn().expect("database");
        let ds = framework::orm::DataStore::new(conn, base.clone());
        ds.set_stage(framework::orm::Stage::Draft);
        let _current = ds.enter();
        print!("{}", search_context_cli::run(&engine, &std::fs::read_to_string(path).expect("cases file"), &ds));
        return;
    }
    if std::env::args().nth(1).as_deref() == Some("dcf-cases") {
        print!("{}", dcf_cli::run(&admin_engine));
        return;
    }
    if std::env::args().nth(1).as_deref() == Some("ssviewer-cases") {
        print!("{}", ssviewer_cli::run(&engine));
        return;
    }
    if std::env::args().nth(1).as_deref() == Some("requirements-cases") {
        let path = std::env::args().nth(2).expect("cases file");
        print!("{}", requirements_cli::run(&engine, &std::fs::read_to_string(path).expect("cases file")));
        return;
    }
    if std::env::args().nth(1).as_deref() == Some("embed-cases") {
        let path = std::env::args().nth(2).expect("cases file");
        print!("{}", embed_cli::run(&engine, &std::fs::read_to_string(path).expect("cases file")));
        return;
    }
    if std::env::args().nth(1).as_deref() == Some("relation-validation") {
        print!("{}", relation_validation_cli::run());
        return;
    }
    if std::env::args().nth(1).as_deref() == Some("fixture-load") {
        let path = std::env::args().nth(2).expect("fixture file");
        print!("{}", fixture_cli::run(&path, &db, &base));
        return;
    }
    if std::env::args().nth(1).as_deref() == Some("forms-cases") {
        let path = std::env::args().nth(2).expect("cases file");
        print!("{}", forms_cli::run(&engine, &std::fs::read_to_string(path).expect("cases file"), &db, &base));
        return;
    }

    // requestprocessors.yml: TrustedProxyIPs / AllowedHosts from the environment
    framework::control::middleware::trusted_proxy_middleware::TrustedProxyMiddleware::set_trusted_proxy_ips(
        env.get("SS_TRUSTED_PROXY_IPS").cloned().or_else(|| std::env::var("SS_TRUSTED_PROXY_IPS").ok()),
    );
    if let Err(e) = framework::control::middleware::allowed_hosts_middleware::AllowedHostsMiddleware::set_allowed_hosts(
        env.get("SS_ALLOWED_HOSTS").cloned().or_else(|| std::env::var("SS_ALLOWED_HOSTS").ok()).as_deref(),
    ) {
        panic!("{e}");
    }
    if std::env::args().nth(1).as_deref() == Some("useragent") {
        // tools/useragent-compare.sh: UserAgentParser over the keys of a JSON corpus (tools/useragent-php.php)
        let path = std::env::args().nth(2).expect("corpus");
        let corpus: serde_json::Map<String, serde_json::Value> = serde_json::from_str(&std::fs::read_to_string(path).expect("corpus")).expect("json");
        for ua in corpus.keys() {
            let r = phpuseragentparser::UserAgentParser.parse(ua);
            println!("{}", serde_json::json!([r.platform(), r.browser(), r.browser_version()]));
        }
        return;
    }
    if std::env::args().nth(1).as_deref() == Some("readingmode") {
        // tools/readingmode-compare.sh: ReadingMode and the Versioned reading mode getters (tools/readingmode-php.php)
        use versioned::reading_mode::ReadingMode;
        use serde_json::{json, Value};
        let path = std::env::args().nth(2).expect("cases");
        let cases: Vec<(String, Value)> = serde_json::from_str(&std::fs::read_to_string(path).expect("cases")).expect("json");
        let pairs = |v: &Value| -> Vec<(String, String)> {
            match v {
                Value::Object(m) => m.iter().map(|(k, v)| (k.clone(), v.as_str().unwrap_or_default().to_string())).collect(),
                Value::String(s) => framework::control::parse_query(s),
                _ => vec![],
            }
        };
        let obj = |r: Result<Option<Vec<(String, String)>>, String>| -> Value {
            match r {
                Ok(Some(p)) => Value::Object(p.into_iter().map(|(k, v)| (k, Value::String(v))).collect()),
                Ok(None) => Value::Null,
                Err(e) => json!({"error": format!("InvalidArgumentException: {e}")}),
            }
        };
        for (f, arg) in cases {
            let s = arg.as_str().unwrap_or_default();
            let r = match f.as_str() {
                "toDataQueryParams" => obj(ReadingMode::to_data_query_params(s)),
                "toQueryString" => obj(ReadingMode::to_query_string(s)),
                "fromDataQueryParams" => json!(ReadingMode::from_data_query_params(&pairs(&arg))),
                "fromQueryString" => json!(ReadingMode::from_query_string(&pairs(&arg))),
                "validateStage" => match ReadingMode::validate_stage(s) {
                    Ok(()) => json!("ok"),
                    Err(e) => json!({"error": format!("InvalidArgumentException: {e}")}),
                },
                "mode" => {
                    use versioned::versioned as v;
                    let mode = ReadingMode::from_query_string(&pairs(&arg)).unwrap_or_else(|| v::DEFAULT_READING_MODE.to_string());
                    json!([mode, v::get_stage(&mode), v::current_archived_date(&mode), v::current_archived_stage(&mode)])
                }
                _ => Value::Null,
            };
            println!("{r}");
        }
        return;
    }
    if std::env::args().nth(1).as_deref() == Some("mime") {
        // tools/mime-compare.sh: MimeUploadValidator over the files of a directory (tools/mime-php.php)
        let dir = std::env::args().nth(2).expect("directory");
        let mut paths: Vec<PathBuf> = std::fs::read_dir(&dir).expect("directory").filter_map(|e| e.ok().map(|e| e.path())).collect();
        paths.sort();
        for path in paths {
            let data = std::fs::read(&path).unwrap_or_default();
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let tmp = framework::control::request::UploadedFile { name: name.clone(), content_type: "application/octet-stream".into(), size: data.len(), error: 0, data };
            let mut v = assets::upload_validator::UploadValidator::default();
            let mut mv = mimevalidator::MimeUploadValidator::new(&mut v);
            let finfo = mimevalidator::finfo::mime_type(&tmp.data);
            let exp = match mv.get_expected_mime_types(&tmp.name) {
                Ok(e) => e.join(","),
                Err(e) => format!("error {e}"),
            };
            let ok = mv.validate(&tmp, &engine.i18n);
            println!("{name} | {finfo} | {exp} | {} | {}", if ok { "ok" } else { "fail" }, v.errors.join(" / "));
        }
        return;
    }
    let _ = framework::security::DEFAULT_ADMIN.set((
        env.get("SS_DEFAULT_ADMIN_USERNAME").cloned().unwrap_or_default(),
        env.get("SS_DEFAULT_ADMIN_PASSWORD").cloned().unwrap_or_default(),
    ));
    let app = Arc::new(App {
        engine,
        login_engine,
        admin_engine,
        rate_limiter: Default::default(),
        // session.save_path of the PHP installation (files handler) when sessions are shared with PHP,
        // else sys_get_temp_dir() as PHP's default
        session_path: std::env::var("SS_SESSION_PATH").map(PathBuf::from).unwrap_or_else(|_| std::env::temp_dir()),
        pool: framework::orm::pool(&db, blocking),
        cfg: AppConfig {
            generator: generator(&base),
            env_type: env.get("SS_ENVIRONMENT_TYPE").cloned().unwrap_or_else(|| "live".into()),
        },
    });

    // session.save_path for the sessions made outside of a request (Director::test())
    framework::control::session::Session::set_save_path(app.session_path.clone());
    // HTTP::get_mime_type(): finfo of the server
    framework::control::http::HTTP::set_finfo(mimevalidator::finfo::mime_type);
    // DatabaseSessionHandler: a connection of the pool
    {
        let pool = app.pool.clone();
        framework::control::session_handler::database_session_handler::DatabaseSessionHandler::set_connector(Box::new(move || pool.get_conn().ok()));
    }
    // Director::test(): the page handler with a connection of its own
    {
        let app = app.clone();
        framework::control::director::set_test_handler(move |req| {
            let conn = app.pool.get_conn().expect("db connection");
            let ctx = cms::controller::AppCtx {
                engine: &app.engine,
                login_engine: &app.login_engine,
                admin_engine: &app.admin_engine,
                cfg: &app.cfg,
                rate_limiter: &app.rate_limiter,
                session_path: app.session_path.clone(),
            };
            cms::controller::handle(req, conn, &ctx)
        });
    }

    if let Some(mode) = std::env::args().nth(1).filter(|m| m == "shortcode" || m == "roundtrip") {
        let mut input = String::new();
        std::io::Read::read_to_string(&mut std::io::stdin(), &mut input).unwrap();
        let conn = app.pool.get_conn().expect("db");
        print!("{}", cms::controller::shortcode_cli(&mode, &input, conn, &app.engine, &app.cfg));
        return;
    }
    if is_sake {
        let conn = app.pool.get_conn().expect("db");
        let mut ds = framework::orm::DataStore::new(conn, base.clone());
        // DevelopmentAdmin / CLI: writes go to the draft stage
        ds.stage = framework::orm::Stage::Draft;
        // Director::host() in the CLI: SS_BASE_URL's host, else gethostname()
        ds.host = env
            .get("SS_BASE_URL")
            .and_then(|u| u.split("://").nth(1).map(|h| h.split('/').next().unwrap_or("").to_string()))
            .filter(|h| !h.is_empty())
            .or_else(framework::cli::sake::Sake::gethostname);
        let args: Vec<String> = std::env::args().skip(2).collect();
        // BuildTask subclasses of the installed modules (framework's own register in Sake::run)
        assets::register_tasks();
        reports::register_tasks();
        // NavigateCommand: HTTPApplication over the booted kernel
        let nav_app = app.clone();
        framework::cli::command::navigate_command::NavigateCommand::set_application(Box::new(move |req| {
            let conn = nav_app.pool.get_conn().expect("db connection");
            framework::forms::html_editor::html_editor_config::reset();
        // Permission::$cache_permissions lives for one PHP request
        framework::security::permission::Permission::reset();
        // the ORM's static query caches (SQLSelect::$cachedQueries, DataObject::$_cache_get_one) live for one PHP request
        framework::orm::queries::sql_select::SQLSelect::reset("");
        framework::orm::data_object::DataObject::flush_get_one_cache();
            let ctx = cms::controller::AppCtx {
                engine: &nav_app.engine,
                login_engine: &nav_app.login_engine,
                admin_engine: &nav_app.admin_engine,
                cfg: &nav_app.cfg,
                rate_limiter: &nav_app.rate_limiter,
                session_path: nav_app.session_path.clone(),
            };
            cms::controller::handle(req, conn, &ctx)
        }));
        std::process::exit(framework::cli::sake::Sake::run(&ds, &args, sake_created_db));
    }
    if std::env::args().nth(1).as_deref() == Some("search-cases") {
        let path = std::env::args().nth(2).expect("cases file");
        let conn = app.pool.get_conn().expect("db");
        let ds = framework::orm::DataStore::new(conn, base.clone());
        print!("{}", search_cli::run(ds, &app.engine, &std::fs::read_to_string(path).expect("cases file")));
        return;
    }
    if std::env::args().nth(1).as_deref() == Some("scaffolder-cases") {
        let path = std::env::args().nth(2).expect("cases file");
        let conn = app.pool.get_conn().expect("db");
        let ds = framework::orm::DataStore::new(conn, base.clone());
        print!("{}", scaffolder_cli::run(ds, &app.engine, &std::fs::read_to_string(path).expect("cases file")));
        return;
    }
    if std::env::args().nth(1).as_deref() == Some("schema-cases") {
        let mut input = String::new();
        std::io::Read::read_to_string(&mut std::io::stdin(), &mut input).unwrap();
        let conn = app.pool.get_conn().expect("db");
        let ds = framework::orm::DataStore::new(conn, base.clone());
        // a CLI script outside VersionedHTTPMiddleware: no reading mode, the draft tables
        ds.set_stage(framework::orm::Stage::Draft);
        print!("{}", schema_cli::run(&ds, &input));
        return;
    }
    if std::env::args().nth(1).as_deref() == Some("orm") {
        let mut input = String::new();
        std::io::Read::read_to_string(&mut std::io::stdin(), &mut input).unwrap();
        let conn = app.pool.get_conn().expect("db");
        let mut ds = framework::orm::DataStore::new(conn, base.clone());
        print!("{}", orm_cli::run(&mut ds, &db.name, &input));
        return;
    }
    if std::env::args().nth(1).as_deref() == Some("image-tpl") {
        let mut input = String::new();
        std::io::Read::read_to_string(&mut std::io::stdin(), &mut input).unwrap();
        let id: i64 = std::env::args().nth(2).and_then(|a| a.parse().ok()).unwrap_or(0);
        let stage = if std::env::args().nth(3).as_deref() == Some("Stage") { framework::orm::Stage::Draft } else { framework::orm::Stage::Live };
        let conn = app.pool.get_conn().expect("db");
        print!("{}", cms::view::image_template_cli(&input, id, stage, conn, &app.engine, &app.cfg.generator, &app.cfg.env_type));
        return;
    }

    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(workers)
        .max_blocking_threads(blocking)
        .enable_all()
        .build()
        .unwrap();
    rt.block_on(async move {
        let public = base.join("public");
        let pages = axum::routing::any(page_handler).with_state(app.clone());
        let router = Router::new()
            .fallback_service(ServeDir::new(public).append_index_html_on_directories(false).call_fallback_on_method_not_allowed(true).fallback(pages))
            .layer(axum::middleware::from_fn(deny_dotfiles));
        let listener = tokio::net::TcpListener::bind(&listen).await.unwrap();
        eprintln!("ss-rust listening on http://{listen} (base {})", base.display());
        axum::serve(listener, router.into_make_service_with_connect_info::<std::net::SocketAddr>()).await.unwrap();
    });
}

/// nginx `location ~ /\. { deny all; }` – never serve dotfiles/dirs (assets/.protected, .htaccess)
async fn deny_dotfiles(req: Request, next: axum::middleware::Next) -> Response {
    if req.uri().path().contains("/.") {
        let mut r = Response::new(Body::from("403 Forbidden"));
        *r.status_mut() = StatusCode::FORBIDDEN;
        return r;
    }
    next.run(req).await
}

async fn page_handler(
    State(app): State<Arc<App>>,
    axum::extract::ConnectInfo(addr): axum::extract::ConnectInfo<std::net::SocketAddr>,
    req: Request,
) -> Response {
    let (parts, body) = req.into_parts();
    let body = axum::body::to_bytes(body, 8 * 1024 * 1024).await.unwrap_or_default().to_vec();
    let mut http_req = framework::control::request::HttpRequest {
        method: parts.method.to_string(),
        path: parts.uri.path().to_string(),
        query: parts.uri.query().map(|s| s.to_string()),
        host: parts.headers.get("host").and_then(|h| h.to_str().ok()).unwrap_or("localhost").to_string(),
        headers: parts
            .headers
            .iter()
            .map(|(k, v)| (k.to_string(), String::from_utf8_lossy(v.as_bytes()).into_owned()))
            .collect(),
        body,
        ip: addr.ip().to_string(),
        scheme: String::new(),
    };
    // Director middlewares: TrustedProxyMiddleware, then AllowedHostsMiddleware
    if let Some(scheme) = framework::control::middleware::trusted_proxy_middleware::TrustedProxyMiddleware::process(&mut http_req) {
        http_req.scheme = scheme;
    }
    let invalid_host = framework::control::middleware::allowed_hosts_middleware::AllowedHostsMiddleware::process(&http_req);
    let res = tokio::task::spawn_blocking(move || {
        if let Some(r) = invalid_host {
            return r;
        }
        let conn = app.pool.get_conn().expect("db connection");
        // HTMLEditorConfig's static state lives for one PHP request
        framework::forms::html_editor::html_editor_config::reset();
        // Permission::$cache_permissions lives for one PHP request
        framework::security::permission::Permission::reset();
        // the ORM's static query caches (SQLSelect::$cachedQueries, DataObject::$_cache_get_one) live for one PHP request
        framework::orm::queries::sql_select::SQLSelect::reset("");
        framework::orm::data_object::DataObject::flush_get_one_cache();
        let ctx = cms::controller::AppCtx {
            engine: &app.engine,
            login_engine: &app.login_engine,
            admin_engine: &app.admin_engine,
            cfg: &app.cfg,
            rate_limiter: &app.rate_limiter,
            session_path: app.session_path.clone(),
        };
        cms::controller::handle(&http_req, conn, &ctx)
    })
    .await
    .unwrap();

    // ProtectedFileController responses stream a file from the asset store
    let sendfile = res.headers.iter().find(|(k, _)| *k == "x-sendfile").map(|(_, v)| v.clone());
    let body = match sendfile {
        Some(p) => Body::from(tokio::fs::read(p).await.unwrap_or_default()),
        None => Body::from(res.body),
    };
    let mut out = Response::new(body);
    *out.status_mut() = StatusCode::from_u16(res.status).unwrap();
    // HTTPResponse::setStatusDescription(): a reason phrase other than the standard one
    if let Some(reason) = res.headers.iter().find(|(k, _)| *k == framework::control::REASON_PHRASE_HEADER) {
        if let Ok(p) = hyper::ext::ReasonPhrase::try_from(reason.1.clone().into_bytes()) {
            out.extensions_mut().insert(p);
        }
    }
    for (k, v) in res.headers.into_iter().filter(|(k, _)| *k != "x-sendfile" && *k != framework::control::REASON_PHRASE_HEADER) {
        if let Ok(v) = HeaderValue::from_str(&v) {
            out.headers_mut().append(k, v);
        }
    }
    out
}
