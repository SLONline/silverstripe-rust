# Silverstripe Rust

An **unofficial**, class-by-class port of [Silverstripe CMS 6](https://www.silverstripe.org/) and
Silverstripe Framework 6 from PHP to Rust.

The goal is 1:1 compatibility with a PHP Silverstripe 6 project: the same database schema and data, the same
`assets/` folder, the same `.ss` templates, JavaScript and CSS, the same YAML configuration and `.env`. The
Rust server and the PHP site can run side by side on one database and one project folder.

> **Not affiliated with Silverstripe Limited.** Silverstripe is a trademark of Silverstripe Limited. This
> project is an independent port by [SLONline](https://www.slonline.sk), made in the open and offered back to
> the Silverstripe community. It is not endorsed, supported or reviewed by Silverstripe Limited.

> **Status: experimental.** Do not run it in production yet.

## How it is built

- **One crate per Composer package.** `vendor/<vendor>/<package>` becomes `crates/<vendor>/<package>`
  (`silverstripe/framework` → `crates/silverstripe/framework`, crate `silverstripe-framework`).
- **One PHP class per Rust file.** `SilverStripe\ORM\DataList` lives in
  `crates/silverstripe/framework/src/orm/data_list.rs`, so the PHP API docs map directly onto the source.
- **Verified against PHP, not just unit-tested.** Every area has a comparison script in `tools/` that runs
  the same input through PHP Silverstripe and through Rust and diffs the output byte for byte (rendered
  HTML, HTTP headers, SQL queries, database state after a write, files written to `assets/`).
- **Original front-end assets.** Templates, JavaScript, CSS and language files are not copied into this
  repository. `ss-rust new` downloads the original Silverstripe packages, just as
  `composer create-project silverstripe/installer` does.

Progress per package and class is tracked in [docs/roadmap](docs/roadmap/README.md).

## Packages

| crate | ports |
|---|---|
| `crates/silverstripe/framework` | `silverstripe/framework` (Control, ORM, Forms, Security, i18n, View, Dev, CLI `sake`) |
| `crates/silverstripe/config` | `silverstripe/config` |
| `crates/silverstripe/template-engine` | `silverstripe/template-engine` (`.ss` template parser and engine) |
| `crates/silverstripe/versioned` | `silverstripe/versioned` |
| `crates/silverstripe/assets` | `silverstripe/assets` |
| `crates/silverstripe/siteconfig` | `silverstripe/siteconfig` |
| `crates/silverstripe/cms` | `silverstripe/cms` |
| `crates/silverstripe/errorpage` | `silverstripe/errorpage` |
| `crates/silverstripe/admin` | `silverstripe/admin` |
| `crates/silverstripe/asset-admin` | `silverstripe/asset-admin` |
| `crates/silverstripe/versioned-admin` | `silverstripe/versioned-admin` |
| `crates/silverstripe/reports` | `silverstripe/reports` |
| `crates/silverstripe/login-forms` | `silverstripe/login-forms` |
| `crates/silverstripe/session-manager` | `silverstripe/session-manager` |
| `crates/silverstripe/mimevalidator` | `silverstripe/mimevalidator` |
| `crates/silverstripe/htmleditor-tinymce` | `silverstripe/htmleditor-tinymce` |
| `crates/silverstripe/installer` | `silverstripe/installer` (`ss-rust new`) |
| `crates/symfony/*`, `crates/egulias/*`, `crates/masterminds/*`, `crates/doctrine/*`, `crates/embed/*`, `crates/donatj/*` | PHP libraries that Silverstripe depends on |
| `crates/php/*` | wire formats of PHP extensions (igbinary, memcached, redis), so caches and sessions are shared with PHP |
| `app` | the `ss-rust` binary: web server (axum), `sake`, installer |

## Getting started

Requirements: Rust stable (edition 2024) and MySQL 8 or MariaDB. PHP and Composer are not needed.

```bash
cargo install --path app
ss-rust new my-app --db-user <user> --db-password <password>
cd my-app
ss-rust sake db:build --flush
ss-rust                       # http://127.0.0.1:8081
```

The full walkthrough is in [docs/00_Getting_Started/01_Installation.md](docs/00_Getting_Started/01_Installation.md); all documentation starts at [docs/README.md](docs/README.md).

To run an existing PHP Silverstripe 6 project with Rust, point `SS_BASE_PATH` at its folder; the server reads
the project's `.env`.

## Performance

On the default installer site, measured on a quiet 4-core laptop, the Rust server answered 10 to 13 times
more page requests per second than PHP 8.5 with opcache (nginx + php-cgi), at both concurrency 1 and 16,
with a median page time of about 7 ms against about 90 ms. The Rust server used about 88 MB of memory
against about 256 MB for the PHP pool. The method and all numbers are in [docs/02_Developer_Guides/08_Performance/02_Benchmark.md](docs/02_Developer_Guides/08_Performance/02_Benchmark.md).

## Development

```bash
cargo build --workspace
cargo test --workspace
```

The comparison scripts in `tools/` need a PHP Silverstripe 6 reference project next to this repository; see
[docs/05_Contributing/01_Development.md](docs/05_Contributing/01_Development.md) and [ROADMAP.md](ROADMAP.md).

Contributions are welcome, see [CONTRIBUTING.md](CONTRIBUTING.md).

## License

[BSD-3-Clause](LICENSE), the same license as Silverstripe. The licenses and notices of the ported packages
are in [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).
