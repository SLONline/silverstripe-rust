//! silverstripe/installer – `ss-rust new <dir>`, the Rust counterpart of
//! `composer create-project silverstripe/installer <dir>`.
//!
//! The project is laid out exactly as composer lays out a PHP project, so the same folder runs on
//! PHP (after `composer install`) and on ss-rust with the same database and assets:
//!
//! 1. the root package: silverstripe/installer at [`INSTALLER_VERSION`] (GitHub dist zip, as
//!    `composer create-project --prefer-dist`)
//! 2. `composer.lock`: the lock the Rust port is verified against ([`LOCK`]); its packages are
//!    downloaded and extracted (composer's ZipDownloader) to their install paths (composer/installers:
//!    `silverstripe-theme` → `themes/<name>`, everything else → `vendor/<name>`)
//! 3. `vendor/composer/installed.json` and the autoload maps (composer's AutoloadGenerator)
//! 4. silverstripe/recipe-plugin: the recipes' `project-files` / `public-files`
//! 5. silverstripe/vendor-plugin: `extra.expose` folders linked into `public/_resources`
//! 6. `.env` from the given database / admin settings

pub mod autoload;
pub mod dist;
pub mod env;
pub mod recipe_plugin;
pub mod vendor_plugin;

use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

/// silverstripe/installer release the root files come from
pub const INSTALLER_VERSION: &str = "6.3.0";
/// composer.lock of silverstripe/installer the Rust port is verified against (the reference PHP project)
pub const LOCK: &str = include_str!("../resources/composer.lock");

/// What `ss-rust new` should make
#[derive(Debug, Clone)]
pub struct Options {
    /// The project folder to create.
    pub dir: PathBuf,
    /// install `packages-dev` too (composer create-project's default; ss-rust does not need them)
    pub dev: bool,
    /// The `.env` settings; `None` writes no `.env`.
    pub env: Option<env::EnvOptions>,
    /// a composer.lock other than [`LOCK`]
    pub lock: Option<PathBuf>,
    /// Print no progress messages.
    pub quiet: bool,
}

/// One package of composer.lock and where it goes
#[derive(Debug, Clone)]
pub struct Package {
    /// The package entry of composer.lock.
    pub json: Map<String, Value>,
    /// relative to the project (`vendor/silverstripe/framework`, `themes/startup-theme`)
    pub install_path: String,
    /// Whether the package comes from `packages-dev`.
    pub dev: bool,
}

impl Package {
    /// The package name (`vendor/name`).
    pub fn name(&self) -> &str {
        self.json.get("name").and_then(Value::as_str).unwrap_or_default()
    }
    /// The package type (`library` when not set).
    pub fn kind(&self) -> &str {
        self.json.get("type").and_then(Value::as_str).unwrap_or("library")
    }
    /// The package's `extra` object, if any.
    pub fn extra(&self) -> Option<&Map<String, Value>> {
        self.json.get("extra").and_then(Value::as_object)
    }
}

/// composer/installers + silverstripe/vendor-plugin: the install path of a package
pub fn install_path(name: &str, kind: &str) -> String {
    let short = name.rsplit('/').next().unwrap_or(name);
    match kind {
        // composer/installers SilverStripeInstaller: 'theme' => 'themes/{$name}/'
        "silverstripe-theme" => format!("themes/{short}"),
        // 'module' => '{$name}/' (SS3-style modules in the project root)
        "silverstripe-module" => short.to_string(),
        _ => format!("vendor/{name}"),
    }
}

/// The packages of a composer.lock in lock order (packages, then packages-dev when `dev`)
pub fn lock_packages(lock: &Value, dev: bool) -> Vec<Package> {
    let mut out = vec![];
    for (key, is_dev) in [("packages", false), ("packages-dev", true)] {
        if is_dev && !dev {
            continue;
        }
        for p in lock.get(key).and_then(Value::as_array).into_iter().flatten() {
            let Some(json) = p.as_object().cloned() else { continue };
            let name = json.get("name").and_then(Value::as_str).unwrap_or_default().to_string();
            let kind = json.get("type").and_then(Value::as_str).unwrap_or("library").to_string();
            if kind == "metapackage" {
                continue;
            }
            out.push(Package { install_path: install_path(&name, &kind), json, dev: is_dev });
        }
    }
    out
}

fn log(opts: &Options, msg: impl AsRef<str>) {
    if !opts.quiet {
        eprintln!("{}", msg.as_ref());
    }
}

/// `composer create-project silverstripe/installer <dir>` without PHP
pub fn create_project(opts: &Options) -> Result<(), String> {
    let dir = &opts.dir;
    if dir.exists() && std::fs::read_dir(dir).map_err(|e| e.to_string())?.next().is_some() {
        return Err(format!("Project directory \"{}\" is not empty.", dir.display()));
    }
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let dir = dir.canonicalize().map_err(|e| e.to_string())?;
    let cache = dist::Cache::default_dir();

    // 1. the root package
    log(opts, format!("Creating a \"silverstripe/installer\" project at \"{}\"", dir.display()));
    log(opts, format!("Installing silverstripe/installer ({INSTALLER_VERSION})"));
    let installer_url = format!("https://codeload.github.com/silverstripe/silverstripe-installer/legacy.zip/refs/tags/{INSTALLER_VERSION}");
    let zip = cache.fetch("silverstripe/installer", INSTALLER_VERSION, &installer_url)?;
    dist::extract(&zip, &dir)?;

    // 2. composer.lock and its packages
    let lock_src = match &opts.lock {
        Some(p) => std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))?,
        None => LOCK.to_string(),
    };
    let lock: Value = serde_json::from_str(&lock_src).map_err(|e| format!("composer.lock: {e}"))?;
    std::fs::write(dir.join("composer.lock"), &lock_src).map_err(|e| e.to_string())?;
    let packages = lock_packages(&lock, opts.dev);
    log(opts, "Installing dependencies from lock file");
    log(opts, format!("Package operations: {} installs, 0 updates, 0 removals", packages.len()));
    dist::install_all(&cache, &packages, &dir, |p| {
        log(opts, format!("  - Installing {} ({})", p.name(), p.json.get("version").and_then(Value::as_str).unwrap_or_default()))
    })?;

    // 3. vendor/composer
    log(opts, "Generating autoload files");
    autoload::write_installed_json(&dir, &packages, opts.dev)?;
    autoload::write_autoload_maps(&dir, &packages)?;

    // 4. silverstripe/recipe-plugin
    let installed = recipe_plugin::install_project_files(&dir, &packages, |m| log(opts, m))?;
    recipe_plugin::update_root_composer_json(&dir, &installed)?;

    // 5. silverstripe/vendor-plugin
    log(opts, "Exposing web directories");
    vendor_plugin::expose_all(&dir, &packages)?;

    // 6. .env
    if let Some(env) = &opts.env {
        env::write_env(&dir, env)?;
        log(opts, "Created .env");
    }
    Ok(())
}

/// Parse `ss-rust new` arguments and run it; the exit code
pub fn run_cli(args: &[String]) -> i32 {
    match parse_args(args) {
        Ok(None) => {
            println!("{}", usage());
            0
        }
        Ok(Some(opts)) => match create_project(&opts) {
            Ok(()) => {
                println!("{}", next_steps(&opts));
                0
            }
            Err(e) => {
                eprintln!("\n  [ERROR] {e}\n");
                1
            }
        },
        Err(e) => {
            eprintln!("{e}\n\n{}", usage());
            2
        }
    }
}

/// The help text of `ss-rust new`.
pub fn usage() -> String {
    format!(
        "Usage: ss-rust new <directory> [options]

Creates a Silverstripe CMS project (silverstripe/installer {INSTALLER_VERSION}) – the same files as
`composer create-project silverstripe/installer <directory>`, without PHP.

Options:
  --db-host <host>          SS_DATABASE_SERVER (default 127.0.0.1)
  --db-port <port>          SS_DATABASE_PORT (default 3306)
  --db-user <user>          SS_DATABASE_USERNAME (default root)
  --db-password <password>  SS_DATABASE_PASSWORD (default empty)
  --db-name <name>          SS_DATABASE_NAME (default: from the directory name)
  --admin <username>        SS_DEFAULT_ADMIN_USERNAME (default admin)
  --admin-password <pass>   SS_DEFAULT_ADMIN_PASSWORD (default: a random one, printed at the end)
  --env-type <dev|test|live> SS_ENVIRONMENT_TYPE (default dev)
  --no-env                  do not write .env (copy .env.example yourself)
  --dev                     also install require-dev packages (phpunit)
  --lock <composer.lock>    install another lock file
  -q, --quiet               no progress output

Downloads are cached in $SS_RUST_CACHE_DIR (default ~/.cache/ss-rust)."
    )
}

fn parse_args(args: &[String]) -> Result<Option<Options>, String> {
    let mut dir = None;
    let mut env = env::EnvOptions::default();
    let mut write_env = true;
    let mut dev = false;
    let mut lock = None;
    let mut quiet = false;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let (flag, inline) = match a.split_once('=') {
            Some((f, v)) if f.starts_with("--") => (f, Some(v.to_string())),
            _ => (a.as_str(), None),
        };
        let mut value = || inline.clone().or_else(|| it.next().cloned()).ok_or_else(|| format!("Option {flag} needs a value"));
        match flag {
            "-h" | "--help" => return Ok(None),
            "--db-host" => env.db_host = value()?,
            "--db-port" => env.db_port = value()?.parse().map_err(|_| "--db-port: not a number".to_string())?,
            "--db-user" => env.db_user = value()?,
            "--db-password" => env.db_password = value()?,
            "--db-name" => env.db_name = Some(value()?),
            "--admin" => env.admin_username = value()?,
            "--admin-password" => env.admin_password = Some(value()?),
            "--env-type" => env.env_type = value()?,
            "--no-env" => write_env = false,
            "--dev" => dev = true,
            "--lock" => lock = Some(PathBuf::from(value()?)),
            "-q" | "--quiet" => quiet = true,
            f if f.starts_with('-') => return Err(format!("Unknown option {f}")),
            _ if dir.is_none() => dir = Some(PathBuf::from(a)),
            _ => return Err(format!("Unexpected argument {a}")),
        }
    }
    let Some(dir) = dir else { return Ok(None) };
    if !["dev", "test", "live"].contains(&env.env_type.as_str()) {
        return Err(format!("--env-type must be dev, test or live, not {}", env.env_type));
    }
    if env.db_name.is_none() {
        env.db_name = Some(env::database_name_for(&dir));
    }
    if env.admin_password.is_none() {
        env.admin_password = Some(env::random_password());
    }
    Ok(Some(Options { dir, dev, env: write_env.then_some(env), lock, quiet }))
}

fn next_steps(opts: &Options) -> String {
    let dir = opts.dir.display();
    let mut s = format!("\nProject created in {dir}\n");
    if let Some(env) = &opts.env {
        s += &format!(
            "\n  Database:  {}@{}:{}/{}\n  Admin:     {} / {}   (SS_DEFAULT_ADMIN_* in .env)\n",
            env.db_user,
            env.db_host,
            env.db_port,
            env.db_name.as_deref().unwrap_or_default(),
            env.admin_username,
            env.admin_password.as_deref().unwrap_or_default()
        );
    } else {
        s += "\n  Copy .env.example to .env and fill in the database settings.\n";
    }
    s += &format!(
        "\nNext steps:\n  cd {dir}\n  ss-rust sake db:build --flush     # create the database and the default records\n  ss-rust                           # serve http://127.0.0.1:8081 (LISTEN=host:port to change)\n\nThen open http://127.0.0.1:8081/admin and log in as the default admin."
    );
    s
}

/// `to` relative to the directory `from` (both absolute): `../../vendor/x`
pub fn relative_path(from: &Path, to: &Path) -> PathBuf {
    let from: Vec<_> = from.components().collect();
    let to_c: Vec<_> = to.components().collect();
    let common = from.iter().zip(&to_c).take_while(|(a, b)| a == b).count();
    let mut out = PathBuf::new();
    for _ in common..from.len() {
        out.push("..");
    }
    for c in &to_c[common..] {
        out.push(c);
    }
    out
}

/// Composer's JSON formatting: 4-space indent, slashes and unicode unescaped, trailing newline
pub fn composer_json(v: &Value) -> String {
    let mut buf = Vec::new();
    let fmt = serde_json::ser::PrettyFormatter::with_indent(b"    ");
    let mut ser = serde_json::Serializer::with_formatter(&mut buf, fmt);
    serde::Serialize::serialize(v, &mut ser).expect("json");
    String::from_utf8(buf).expect("utf8") + "\n"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn install_paths() {
        assert_eq!(install_path("silverstripe/startup-theme", "silverstripe-theme"), "themes/startup-theme");
        assert_eq!(install_path("silverstripe/framework", "silverstripe-vendormodule"), "vendor/silverstripe/framework");
        assert_eq!(install_path("psr/log", "library"), "vendor/psr/log");
    }

    #[test]
    fn relative_paths() {
        let p = relative_path(Path::new("/p/public/_resources/vendor/silverstripe/admin"), Path::new("/p/vendor/silverstripe/admin/thirdparty"));
        assert_eq!(p, PathBuf::from("../../../../../vendor/silverstripe/admin/thirdparty"));
        let p = relative_path(Path::new("/p/public/_resources/themes/startup-theme"), Path::new("/p/themes/startup-theme/css"));
        assert_eq!(p, PathBuf::from("../../../../themes/startup-theme/css"));
    }

    #[test]
    fn embedded_lock_parses() {
        let lock: Value = serde_json::from_str(LOCK).unwrap();
        let p = lock_packages(&lock, false);
        assert!(p.iter().any(|p| p.name() == "silverstripe/framework"));
        assert!(p.iter().all(|p| !p.dev));
    }
}
