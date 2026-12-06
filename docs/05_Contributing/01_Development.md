# Development

## Layout

The repository is a Cargo workspace in which each crate mirrors one Composer package:
`vendor/<vendor>/<package>` → `crates/<vendor>/<package>`, and each PHP class becomes a struct or trait in a
Rust file of the same name. The rules are in [ROADMAP.md](../../ROADMAP.md), the list of classes and their state
in [docs/roadmap](../roadmap/README.md).

The core is synchronous (the `mysql` crate); axum/tokio are used only at the edge, and every request runs in
`spawn_blocking`. Modules keep their own per-request cache through `DataStore::cache::<T>()` (for example
SiteTree, SiteConfig), so the framework does not depend on the CMS.

## Running

```bash
cargo build --release
./target/release/ss-rust            # http://127.0.0.1:8081, reads the project's .env
```

Variables: `SS_BASE_PATH` (the project folder, see below), `LISTEN` (default `127.0.0.1:8081`),
`WORKERS` (tokio threads, 4), `BLOCKING` (spawn_blocking threads = max. database connections, 32).

## Reference PHP project

Behaviour is verified against a PHP Silverstripe 6 project created from the same `composer.lock` as the
installer (`crates/silverstripe/installer/resources/composer.lock`). By default it is looked up as a folder
named `ss-php` next to the checkout (or set `SS_BASE_PATH`):

```text
<workspace>/
  silverstripe-rust/   this repository
  ss-php/              composer create-project silverstripe/installer ss-php (same lock), served by PHP on :8080
```

The reference database `ss_rust_ref` is never changed. Wider tests use a copy, `ss_rust_test`, filled through
the Silverstripe ORM (`tools/seed-test.php`: nested pages, RedirectorPage, VirtualPage, shortcodes, a renamed
URL, hidden, protected and draft pages), served by a second PHP server on :8082.

## Comparing with PHP

```bash
./compare.sh / /about-us /contact-us /nonexistent /home /about-us/    # byte comparison with PHP on :8080
./bench.sh 15 16 / /about-us /contact-us /nonexistent                # oha: req/s, p50/p99, RSS
tools/test-all.sh                                                     # all comparison scripts
```

`ref/` holds reference responses from PHP. Each area has its own script in `tools/` (`*-compare.sh`,
`*-flow.sh`) with its cases in `tools/*-cases.*`; the script runs the same input through PHP and Rust and diffs
the output, for example:

```bash
tools/login-flow.sh                                   # the whole login flow, PHP vs Rust (writes to ss_rust_test)
tools/session-compare.sh $(cat urls-test.txt)         # pages as a logged-in editor
tools/sc-compare.sh parse                             # shortcodes
```

## Parallel work

One git worktree per area, each with its own ports and database: `tools/wt-new.sh <area> <slot>`,
`tools/wt-start.sh`, `tools/test-all.sh`, `tools/wt-stop.sh`.
