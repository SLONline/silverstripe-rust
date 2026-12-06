# CLI

`ss-rust sake` is the port of `vendor/bin/sake` (Symfony Console based `Sake` of Silverstripe 6), with the same
commands and output:

```bash
ss-rust sake                       # list of commands
ss-rust sake db:build --flush      # build the database (dev/build)
ss-rust sake db:cleanup            # remove obsolete tables
ss-rust sake db:defaults           # create default records
ss-rust sake config:dump           # the merged configuration
ss-rust sake config:audit
ss-rust sake navigate /about-us    # render a URL in the CLI
ss-rust sake tasks                 # list BuildTasks
ss-rust sake tasks:<name>          # run a BuildTask
```

Build tasks of the ported modules (for example `i18nTextCollectorTask`, `InterventionBackendCacheFlushTask`,
`CheckExternalLinksTask`) are registered by their crates with `framework::dev::task_runner::TaskRunner::register`.
A project task is a Rust type implementing the build task trait of `framework::dev::build_task`, registered the
same way at start-up.

Other subcommands of the binary:

| command | |
|---|---|
| `ss-rust` | run the HTTP server |
| `ss-rust new <folder>` | create a project, see [Installation](../../00_Getting_Started/01_Installation.md) |
| `ss-rust <name>-cases`, `ss-rust orm`, … | runners used by the comparison scripts in `tools/` |

Official counterpart: [CLI](https://docs.silverstripe.org/en/6/developer_guides/cli/).
