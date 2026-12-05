# Contributing

Thank you for your interest in Silverstripe Rust.

## Rules of the port

1. **Behaviour comes from PHP.** The reference is the PHP source of the Silverstripe 6 package being ported.
   When Rust and PHP disagree, PHP is right, including its quirks.
2. **One PHP class, one Rust file**, placed under the crate of its Composer package, with the class's
   namespace path in snake case.
3. **Prove it against PHP.** A change that ports behaviour comes with a case for the matching
   `tools/*-compare.sh` script (or a new script) that shows Rust and PHP give the same output.
4. Keep the roadmap in `docs/roadmap/` up to date for the classes you touch.

## Pull requests

- Run `cargo build --workspace` and `cargo test --workspace` before opening a pull request.
- Describe which PHP classes and methods the change ports and how you compared them.
- Keep pull requests to one area (one package or one feature).

## Reporting issues

Open an issue with the PHP behaviour, the Rust behaviour and the smallest input that shows the difference.
For security issues, see [SECURITY.md](SECURITY.md) instead.

Please note that this is an unofficial port: issues about Silverstripe CMS itself belong to the
[Silverstripe repositories](https://github.com/silverstripe).
