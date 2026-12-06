# API documentation

The published API reference of the `master` branch is at
<https://slonline.github.io/silverstripe-rust/api/>, next to these guides
(<https://slonline.github.io/silverstripe-rust/>). `.github/workflows/docs.yml` rebuilds both on every push.

The API reference is generated from the doc comments in the source with `rustdoc`:

```bash
tools/api-docs.sh             # cargo doc --workspace --no-deps, then the index page
tools/api-docs.sh --open      # and open it
JOBS=2 tools/api-docs.sh      # fewer parallel jobs on a small machine
```

The result is in `target/doc/`. Its `index.html` (written by `tools/api-index.py`) has two parts:

- **Packages**, grouped by Composer vendor like [api.silverstripe.org](https://api.silverstripe.org/6/): one entry
  per crate, linking to its rustdoc page.
- **PHP classes**: every PHP class name that a module's doc comment names, linking to the Rust module that ports
  it, with a filter box. To find the Rust counterpart of a class on api.silverstripe.org, type its short name.

Within the crate pages, rustdoc's own search box searches all crates of the workspace.

Only public items are documented. To include private modules as well (for contributors), run
`cargo doc --workspace --no-deps --document-private-items` and then `python3 tools/api-index.py target/doc`.
