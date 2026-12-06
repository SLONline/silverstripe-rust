# Comparing with PHP

A class counts as ported (`[x]` in the [roadmap](../roadmap/README.md)) only when its behaviour has been compared
with PHP Silverstripe. The comparison scripts in `tools/` share one pattern:

1. a case file (`tools/<area>-cases.*`) lists inputs: URLs, ORM operations, template snippets, form
   definitions, cache operations, …
2. a PHP runner (`tools/<area>-php.php`) executes each case through the reference PHP project
3. a Rust runner (an `ss-rust <area>-cases` subcommand, or a test) executes the same cases
4. the script diffs both outputs and prints `OK n, DIFF m`; with `VERBOSE=1` it shows the diffs

Scripts that write to the database work on throwaway copies (`ss_rust_orm_*`, `ss_rust_test*`); the reference
database `ss_rust_ref` is never written. `tools/env.sh` holds the ports, databases and the PHP binary for the
main checkout and for each worktree slot.

```bash
tools/test-all.sh                           # all scripts, one line each
tools/orm-compare.sh tools/orm-cases.txt    # one area
VERBOSE=1 tools/cms-compare.sh listview     # one case with the full diff
```

The PHP extensions `memcached` and `phpredis` are compared against fake servers in `tools/fake-servers`
(no Memcached or Redis server is needed): `tools/redis-compare.sh` and
`MEMC_MORE=… cargo test -p php-memcached --test compare_php -- --ignored`.

## Adding a case

Add the input to the case file of the area, run the script, and fix the Rust side until the diff is empty. If the
difference is in PHP's behaviour that cannot be reproduced (a crash, a race), document it in the roadmap line of
the class instead of skipping the case silently.
