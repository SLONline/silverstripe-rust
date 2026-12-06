# Testing

There are two kinds of tests.

## Unit tests

```bash
cargo test --workspace
```

Unit tests live next to the code (`#[cfg(test)]` modules) and in each crate's `tests/` folder. Some PHP tests of
the original packages are ported where they test pure functions.

## Comparison with PHP

The main guarantee of the port is behavioural: the scripts in `tools/` run the same input through a PHP
Silverstripe 6 reference project and through Rust and diff the output byte for byte (rendered HTML, HTTP
headers, SQL, database state after a write, files written to `assets/`, cache payloads). They need the
reference project and a MySQL server; see [Comparing with PHP](../../05_Contributing/02_Comparing_with_PHP.md).

```bash
tools/test-all.sh          # every comparison script, one summary line each
```

Official counterpart: [Testing](https://docs.silverstripe.org/en/6/developer_guides/testing/). The fixture
loader (`YamlFixture`, `FixtureFactory`) is ported in `framework::dev` and is checked by
`tools/fixture-compare.sh`.
