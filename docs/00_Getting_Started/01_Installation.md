# New project: ss-rust new

The Rust counterpart of `composer create-project silverstripe/installer my-app` from
[Getting Started](https://docs.silverstripe.org/en/6/getting_started/). The project has exactly the same
structure as a PHP project (app/, public/, themes/, vendor/, composer.json/lock, .env), so the same folder,
database and assets run in both PHP and Rust.

## Requirements

- Rust (stable, edition 2024): `rustup` / `cargo`
- MySQL 8 (or MariaDB) with a user that may create a database
- Internet access during `ss-rust new` (packages are downloaded from GitHub, then cached in `~/.cache/ss-rust`)
- PHP and Composer are **not** needed

## 1. Install ss-rust

```bash
git clone https://github.com/SLONline/silverstripe-rust.git
cd silverstripe-rust
cargo install --path app          # binary ~/.cargo/bin/ss-rust
```

(Or run `cargo build --release` and call `./target/release/ss-rust`.)

## 2. Create a project

```bash
ss-rust new my-app --db-user <user> --db-password <password>
```

This takes about 20 s (under 10 s with a warm `~/.cache/ss-rust`). What happens (the same as with Composer):

1. `silverstripe/installer` 6.3.0 is downloaded (root files: `app/_config/theme.yml`, `.env.example`, `public/assets`, …)
2. `composer.lock` is written: exactly the set of packages (recipe-cms 6.3, framework, admin, cms, startup-theme,
   login-forms, tinymce…) the Rust port is verified against; the packages are unpacked into `vendor/` and
   `themes/startup-theme`
3. `vendor/composer/installed.json` and the autoload maps (Rust reads PHP classes, configuration and versions from them)
4. recipe-plugin: `app/_config/mysite.yml`, `app/src/Page.php`, `public/index.php`, `.htaccess` …
5. vendor-plugin: `public/_resources/…` (symlinks to `client/dist`, theme styles and JS)
6. `.env` with the database credentials and the first admin

Options (`ss-rust new --help`):

| option | .env | default |
|---|---|---|
| `--db-host` | `SS_DATABASE_SERVER` | `127.0.0.1` |
| `--db-port` | `SS_DATABASE_PORT` | `3306` |
| `--db-user` | `SS_DATABASE_USERNAME` | `root` |
| `--db-password` | `SS_DATABASE_PASSWORD` | empty |
| `--db-name` | `SS_DATABASE_NAME` | `ss_<folder name>` |
| `--admin` | `SS_DEFAULT_ADMIN_USERNAME` | `admin` |
| `--admin-password` | `SS_DEFAULT_ADMIN_PASSWORD` | random, printed at the end |
| `--env-type` | `SS_ENVIRONMENT_TYPE` | `dev` |
| `--no-env` | no .env is written (copy `.env.example`) | |
| `--dev` | also installs require-dev (phpunit) | |
| `--lock <file>` | a different composer.lock | built in |

## 3. Build the database (dev/build)

```bash
cd my-app
ss-rust sake db:build --flush
```

The equivalent of `vendor/bin/sake db:build --flush` (`dev/build` in SS5, takes a few seconds): creates the
database if it does not exist, the tables and the default records (Home, About Us, Contact Us, the 404/500 error
pages, groups, SiteConfig).

## 4. Run the server

```bash
ss-rust                                   # http://127.0.0.1:8081
LISTEN=0.0.0.0:8000 ss-rust               # another address / port
```

The server serves the static files in `public/` (assets, `_resources`) as well as the pages; no nginx or Apache
is needed. The project is looked up in the current folder (or above it) by `vendor/silverstripe/framework`, or
set with `SS_BASE_PATH=/path/to/project`.

Other variables: `WORKERS` (tokio threads, 4), `BLOCKING` (max. database connections, 32), `SS_SESSION_PATH`
(the folder of PHP session files, when sessions are shared with the PHP version), `SS_ALLOWED_HOSTS`,
`SS_TRUSTED_PROXY_IPS`, `SS_BASE_URL`.

## 5. First login

Open <http://127.0.0.1:8081/admin> and log in with `SS_DEFAULT_ADMIN_USERNAME` /
`SS_DEFAULT_ADMIN_PASSWORD` from `.env`. Further users and passwords are managed in the CMS (Security).

## The same project in PHP

The project is a valid Composer project. To run it in PHP, `composer install` is enough (the lock is the same;
it adds `vendor/autoload.php`) plus a web server with `public/` as the document root. Both versions share the
database and `public/assets`.

## Limitations (for now)

- Project classes: the `ss-rust` binary has the installer's `Page` class built in (without custom fields).
  Custom DataObjects and page types in Rust (the equivalent of `app/src/*.php`) currently mean changing the
  `app` crate of this repository; a separate project crate (`ss-rust new` with a `Cargo.toml`) is the next step.
- The theme list (`SSViewer.themes`) is fixed in the binary for now, as in the installer's `app/_config/theme.yml`
  (`$public`, `startup-theme`, `$default`); changing theme.yml has no effect yet. Templates in
  `themes/startup-theme/templates` can be edited directly.
- Silverstripe versions other than the one in the lock file are not verified (`--lock` is at your own risk).

## Verified (2026-12-05, Intel Mac, MySQL 8.0.36)

From an empty folder and an empty cache: `ss-rust new` 18 s, `sake db:build --flush` 4 s (database, tables,
Home/About Us/Contact Us, 404/500, groups, default admin); the server returns 200 for `/`, `/about-us` and
`/contact-us` and 404 for `/nope`; logging in as the admin from `.env` redirects to `/admin/pages` (200).
The created tree is byte-identical to `composer create-project` except for require-dev packages and Composer's
PHP-only files (`vendor/autoload.php`, `autoload_real/static.php`, `installed.php`);
`autoload_psr4/classmap/namespaces.php` have the same entries.
