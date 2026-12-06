# Documentation

## These pages

The guides and the API reference of `master` are published on GitHub Pages at
<https://slonline.github.io/silverstripe-rust/> (API under `/api/`) by `.github/workflows/docs.yml` on every push.

The guides are Markdown files in `docs/`, organised like the official
[Silverstripe documentation](https://docs.silverstripe.org/en/6/): `00_Getting_Started`, `02_Developer_Guides`,
`03_Upgrading`, `04_Changelogs`, `05_Contributing`. They are readable on GitHub as they are. Write in English,
describe only what is specific to the Rust port, and link to the official page for behaviour that is the same.
Check every statement against the code; prefer naming the module (`framework::orm::data_list`) over copying code
that can go stale.

A new page has to be added to `docs/SUMMARY.md` (the table of contents of the book) and to the index page of its
section.

### Building the book

The pages can be built into a static site with [mdBook](https://rust-lang.github.io/mdBook/):

```bash
cargo install mdbook          # once
mdbook build docs             # writes docs/book/index.html
mdbook serve docs --open      # live preview
```

The configuration is `docs/book.toml`; the generated `docs/book/` folder is not committed.

## Doc comments and the API reference

Every public item has a doc comment in English:

- a module (file) starts with `//!` naming the PHP class it ports in backticks, then the PHP source file:
  ``//! `SilverStripe\Forms\FormField` (framework/src/Forms/FormField.php): …``
  The API index uses this line to link PHP class names to Rust modules.
- a function or method that ports a PHP method names it: ``/// `FormField::Title()`: the field's title …``,
  and mentions differences from PHP.
- fields, variants and constants get one line.

Check for missing doc comments with:

```bash
RUSTFLAGS="-W missing_docs" cargo check -p silverstripe-framework --lib
```

Build the API reference, grouped by Composer package like [api.silverstripe.org](https://api.silverstripe.org/6/):

```bash
tools/api-docs.sh             # target/doc/index.html
tools/api-docs.sh --open
```

See [api/README.md](../api/README.md).
