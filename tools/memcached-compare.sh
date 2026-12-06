#!/bin/bash
# Compares php-memcached (the reference PHP's memcached.so on libmemcached) with the Rust port
# (crates/php/memcached): the PHP fixture scripts in tools/fake-servers/ run against the fake servers
# (tools/fake-servers/memcached.py), then the ignored tests of crates/php/memcached/tests/compare_php.rs
# replay them with the port against the same servers and compare return values, result codes, last
# errors, what was stored and the requests on the wire.
# Usage: tools/memcached-compare.sh [fixture|ops|more|io ...]   (default: all four)
# Env: OUT=dir keeps the fixtures and logs there; MEMC_BASE=port (default 21300 + 20 * worktree slot).
set -u
source "$(dirname "$0")/env.sh"
cd "$ROOT"
PARTS=("$@")
[ ${#PARTS[@]} -eq 0 ] && PARTS=(fixture ops more io)
OUT=${OUT:-$(mktemp -d "${TMPDIR:-/tmp}/memcached-compare.XXXXXX")}
mkdir -p "$OUT"
BASE=${MEMC_BASE:-$((21300 + 20 * ${SLOT:-0}))}
PHP=("$PHPDIR/php" -c "$INI")
PIDS=()

start() { # NAME ARGS... (the env of the call is the server's)
    local name=$1; shift
    : > "$OUT/ready-$name"
    python3 tools/fake-servers/memcached.py "$@" > "$OUT/ready-$name" 2>&1 &
    PIDS+=($!)
    for _ in $(seq 100); do grep -q ready "$OUT/ready-$name" 2>/dev/null && return; sleep 0.1; done
    echo "fake server $name did not start"; cat "$OUT/ready-$name"; stop; exit 1
}
stop() {
    [ ${#PIDS[@]} -gt 0 ] && kill "${PIDS[@]}" 2>/dev/null && wait "${PIDS[@]}" 2>/dev/null
    PIDS=()
}
trap stop EXIT

cargo build -q -j 2 -p php-memcached --tests || exit 1
TOTAL_OK=0; TOTAL_DIFF=0
# one ignored test of compare_php.rs with its environment; its "ok N, diffs M" line is counted
run_test() { # TEST ENV...
    local test=$1; shift
    env "$@" cargo test -q -j 2 -p php-memcached --test compare_php -- --ignored --nocapture --exact "$test" > "$OUT/$test.out" 2>&1
    local line ok diff
    line=$(grep -E "^ok [0-9]+, diffs [0-9]+|values, [0-9]+ diffs" "$OUT/$test.out" | tail -1)
    if [[ $line =~ ^ok\ ([0-9]+),\ diffs\ ([0-9]+) ]]; then ok=${BASH_REMATCH[1]}; diff=${BASH_REMATCH[2]}
    elif [[ $line =~ ^([0-9]+)\ values,\ ([0-9]+)\ diffs ]]; then diff=${BASH_REMATCH[2]}; ok=$((BASH_REMATCH[1] - diff))
    else ok=0; diff=1; echo "$test: no result"; tail -20 "$OUT/$test.out"; fi
    grep -vE "^(running|test |$|ok [0-9]+, diffs|.*values, [0-9]+ diffs|test result)" "$OUT/$test.out" | head -40
    echo "$test: OK $ok, DIFF $diff"
    TOTAL_OK=$((TOTAL_OK + ok)); TOTAL_DIFF=$((TOTAL_DIFF + diff))
}

for part in "${PARTS[@]}"; do
    case $part in
    fixture)
        P="$BASE,$((BASE + 1)),$((BASE + 2))"
        start fixture $BASE $((BASE + 1)) $((BASE + 2))
        MEMC_PORTS=$P "${PHP[@]}" tools/fake-servers/memcached-fixture.php "$OUT/fixture.json" > "$OUT/fixture.php.out" 2>&1 || { cat "$OUT/fixture.php.out"; exit 1; }
        run_test same_server_flags_and_payload_as_php MEMC_FIXTURE="$OUT/fixture.json"
        stop ;;
    ops)
        : > "$OUT/ops.log"
        start ops $((BASE + 3)) $((BASE + 4)) --log "$OUT/ops.log"
        MEMC_PORTS=$((BASE + 3)),$((BASE + 4)) MEMC_LOG="$OUT/ops.log" "${PHP[@]}" tools/fake-servers/memcached-ops.php "$OUT/ops.json" > "$OUT/ops.php.out" 2>&1 || { cat "$OUT/ops.php.out"; exit 1; }
        : > "$OUT/ops.log"
        run_test same_ops_as_php MEMC_OPS="$OUT/ops.json" MEMC_LOG="$OUT/ops.log"
        stop ;;
    more)
        : > "$OUT/more.log"
        start more $((BASE + 5)) $((BASE + 6)) --log "$OUT/more.log"
        MEMC_FAKE_VERSION=1.4.10 start more-old $((BASE + 7)) --log "$OUT/more.log"
        ENVS=(MEMC_PORTS=$((BASE + 5)),$((BASE + 6)),$((BASE + 7)) MEMC_DEAD_PORT=$((BASE + 19)) MEMC_LOG="$OUT/more.log")
        env "${ENVS[@]}" "${PHP[@]}" tools/fake-servers/memcached-more.php "$OUT/more.json" > "$OUT/more.php.out" 2>&1 || { cat "$OUT/more.php.out"; exit 1; }
        : > "$OUT/more.log"
        run_test same_more_ops_as_php MEMC_MORE="$OUT/more.json" MEMC_LOG="$OUT/more.log"
        stop ;;
    io)
        : > "$OUT/io.log"
        start io $((BASE + 8)) $((BASE + 9)) $((BASE + 10)) --log "$OUT/io.log" --log-connect
        ENVS=(MEMC_PORTS=$((BASE + 8)),$((BASE + 9)),$((BASE + 10)) MEMC_LOG="$OUT/io.log")
        env "${ENVS[@]}" "${PHP[@]}" tools/fake-servers/memcached-io.php "$OUT/io.json" > "$OUT/io.php.out" 2>&1 || { cat "$OUT/io.php.out"; exit 1; }
        : > "$OUT/io.log"
        run_test same_io_as_php MEMC_IO="$OUT/io.json" MEMC_LOG="$OUT/io.log"
        stop ;;
    *) echo "unknown part $part"; exit 1 ;;
    esac
done
echo "memcached: OK $TOTAL_OK, DIFF $TOTAL_DIFF ($OUT)"
