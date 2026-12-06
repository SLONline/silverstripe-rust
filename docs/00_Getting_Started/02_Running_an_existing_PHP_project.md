# Running an existing PHP project

The Rust server reads a PHP Silverstripe 6 project as it is: `.env`, `composer.lock` and
`vendor/composer/installed.json`, the YAML files in `app/_config` and in every module's `_config`, the
templates in `themes/` and the modules, and `public/assets`. Nothing has to be converted.

```bash
cd /path/to/php-project
SS_BASE_PATH=$PWD ss-rust            # http://127.0.0.1:8081
```

Without `SS_BASE_PATH` the project is looked up in the current folder and its parents (the first folder that
contains `vendor/silverstripe/framework`).

## What has to match

- **Package versions.** The port is verified against the package set of
  `crates/silverstripe/installer/resources/composer.lock` (recipe-cms 6.3). Other versions may work but are
  not verified.
- **Project code.** PHP classes in `app/src` are not executed. The binary contains the installer's `Page` class
  (`app/src/page.rs`); other DataObjects, page types, extensions and controllers have to be ported to Rust (see
  [Porting project code](../03_Upgrading/02_Porting_project_code.md)). A table or column that exists in the
  database but not in Rust is left alone.
- **Modules.** Only the modules in the lock file are ported. A third-party module needs its own Rust crate.

## Sharing a database and sessions with PHP

Both versions can serve the same database and `public/assets` at the same time. To share logins, point
`SS_SESSION_PATH` at PHP's `session.save_path`, so both read and write the same session files (PHP's
serialize format). Caches in Memcached or Redis are shared too, because the Rust clients write the same bytes
as PHP's extensions (see [Performance](../02_Developer_Guides/08_Performance/index.md)).

See [Running side by side with PHP](../03_Upgrading/01_Running_side_by_side_with_PHP.md) for a step-by-step
migration.
