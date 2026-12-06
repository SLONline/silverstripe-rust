# Environment variables

The Rust server reads the project's `.env` file with the same parser as PHP
(`SilverStripe\Core\EnvironmentLoader`), so the variables of the official
[environment management](https://docs.silverstripe.org/en/6/getting_started/environment_management/) page
work the same way. Variables set in the process environment take precedence over `.env`, as in PHP.

## Silverstripe variables

These have the same meaning as in PHP Silverstripe 6:

| variable | |
|---|---|
| `SS_ENVIRONMENT_TYPE` | `dev`, `test` or `live` |
| `SS_DATABASE_SERVER`, `SS_DATABASE_PORT`, `SS_DATABASE_SOCKET` | MySQL / MariaDB server |
| `SS_DATABASE_USERNAME`, `SS_DATABASE_PASSWORD` | credentials |
| `SS_DATABASE_NAME`, `SS_DATABASE_PREFIX` | database name and the optional name prefix |
| `SS_DATABASE_FLAGS` | MySQL client flags, e.g. TLS |
| `SS_DEFAULT_ADMIN_USERNAME`, `SS_DEFAULT_ADMIN_PASSWORD` | the default administrator |
| `SS_BASE_URL` | the base URL when it cannot be taken from the request |
| `SS_ALLOWED_HOSTS` | allowed `Host` headers |
| `SS_TRUSTED_PROXY_IPS` | proxies whose `X-Forwarded-*` headers are trusted |
| `SS_TEMP_PATH` | the folder for caches (default: `silverstripe-cache` in the system temp folder) |
| `SS_MANIFESTCACHE`, `SS_IN_MEMORY_CACHE_FACTORY` | cache factories (see [Performance](../02_Developer_Guides/08_Performance/index.md)) |
| `SS_MEMCACHED_DSN`, `SS_REDIS_DSN` | the servers of the in-memory cache factories |
| `SS_FLUSH_ON_DEPLOY` | flush once after a deployment |
| `SS_PROTECTED_ASSETS_PATH` | the protected asset store (default `public/assets/.protected`) |
| `SS_USE_BASIC_AUTH` | HTTP basic authentication for the whole site |
| `SS_DEPRECATION_ENABLED`, `SS_DEPRECATION_SHOW_HTTP`, `SS_DEPRECATION_SHOW_CLI` | deprecation notices |
| `SS_TRACE_DB_QUERY_ORIGIN` | add the calling code to debug SQL output |

## Rust server variables

These only exist in the Rust port:

| variable | default | |
|---|---|---|
| `SS_BASE_PATH` | the current folder or a parent with `vendor/silverstripe/framework` | the project folder |
| `LISTEN` | `127.0.0.1:8081` | the address the HTTP server listens on |
| `WORKERS` | `4` | tokio worker threads |
| `BLOCKING` | `32` | blocking threads for requests, which is also the maximum number of database connections |
| `SS_SESSION_PATH` | the system temp folder | the folder of session files; set it to PHP's `session.save_path` to share logins with PHP |
| `SS_RUST_CACHE_DIR` | `$XDG_CACHE_HOME/ss-rust` or `~/.cache/ss-rust` | the download cache of `ss-rust new` |
| `SS_RUST_DEBUG_SQL` | unset | print every prepared SQL query with its parameters to stderr |
| `SS_RUST_I18N_SAVE_PATH` | unset | where `i18n:textcollector` writes the collected language files |
| `SS_RUST_ASSETS_PATH` | unset | test hook: a different public asset root (used by `tools/image-compare.sh`) |

Other `SS_*` variables found in the source that are not listed here (`SS_CONFIG_DUMP`, `SS_CONTROL_DUMP`,
`SS_INJECTOR_DUMP` and similar) are hooks for the comparison scripts in `tools/` and are not meant for
projects.
