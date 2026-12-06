#!/bin/bash
# Compares phpredis' \Redis (PHP + redis.so) with the Rust port (crates/php/redis, bin redis-cases):
# both run the method calls of the case files against tools/fake-servers/redis.py (on :8160, PHP
# first, then the Rust port against a new server) and the printed return values and the commands on
# the wire are compared per case line.
# Usage: tools/redis-compare.sh [CASEFILE ...]   (default: tools/redis-cases*.txt)
# Env: VERBOSE=1 prints every difference (otherwise the first 40), OUT=dir keeps the outputs there.
set -u
source "$(dirname "$0")/env.sh"
cd "$ROOT"
FILES=("$@")
[ ${#FILES[@]} -eq 0 ] && FILES=(tools/redis-cases.txt tools/redis-cases-replies.txt tools/redis-cases-pconnect.txt tools/redis-cases-sentinel.txt tools/redis-cases-array.txt tools/redis-cases-cluster.txt)
OUT=${OUT:-$(mktemp -d "${TMPDIR:-/tmp}/redis-compare.XXXXXX")}
mkdir -p "$OUT"
cargo build -q -p php-redis --bin redis-cases || exit 1
BIN=$ROOT/target/debug/redis-cases

start() { # PORT LOG [SERVER ARGS...] -> pid in SP
    : > "$OUT/ready-$1"
    python3 tools/fake-servers/redis.py "$@" > "$OUT/ready-$1" 2>&1 &
    SP=$!
    for _ in $(seq 100); do grep -q ready "$OUT/ready-$1" 2>/dev/null && return; sleep 0.1; done
    echo "fake server on :$1 did not start"; cat "$OUT/ready-$1"; kill $SP; exit 1
}

TOTAL_OK=0; TOTAL_DIFF=0
for f in "${FILES[@]}"; do
    name=$(basename "$f" .txt)
    : > "$OUT/$name.php.log"; : > "$OUT/$name.rs.log"
    # a first line "#!server ARGS" gives the fake server more arguments (--sentinel …, --cluster);
    # $PORT, $PORT2 and $PORT3 in them are 8160, 8260 and 8360; a first argument "$PORT,…" is the
    # list of ports the server listens on (a cluster of several nodes)
    SARGS=$(head -1 "$f" | sed -n 's/^#!server //p')
    SARGS=${SARGS//\$PORT3/8360}; SARGS=${SARGS//\$PORT2/8260}; SARGS=${SARGS//\$PORT/8160}
    PORTS=8160
    case "$SARGS" in 8160,*) PORTS=${SARGS%% *}; SARGS=${SARGS#"$PORTS"} ;; esac
    # one after the other on the same ports (host names with ports, as RedisArray hashes them and
    # RedisCluster reports them, are the same then)
    start "$PORTS" --log-full "$OUT/$name.php.log" $SARGS; P1=$SP
    "$PHPDIR/php" -c "$INI" -d extension=redis.so tools/redis-php.php 8160 "$f" > "$OUT/$name.php.out" 2>&1
    kill $P1 2>/dev/null; wait $P1 2>/dev/null
    start "$PORTS" --log-full "$OUT/$name.rs.log" $SARGS; P2=$SP
    "$BIN" 8160 "$f" > "$OUT/$name.rs.out" 2>&1
    kill $P2 2>/dev/null; wait $P2 2>/dev/null
    python3 - "$OUT/$name" "${VERBOSE:-0}" <<'PY'
import json, sys, collections
base, verbose = sys.argv[1], sys.argv[2] == '1'
def outs(p):
    d = collections.OrderedDict()
    for l in open(p, encoding='latin1'):
        l = l.rstrip('\n')
        n = l.split(' ', 1)[0]
        if n.isdigit():
            d[n] = l
        else:
            d.setdefault('?', '')
            d['?'] += l + '\n'
    return d
def wire(p):
    # while the fake server logs connections (FAKE.CONNLOG 1) every command shows its connection,
    # numbered in the order the connections appear, and every new connection is "<connect cN :port>"
    w = collections.defaultdict(list); case = '0'; conns = {}; connlog = False
    def cid(n):
        return 'c%d' % conns.setdefault(n, len(conns) + 1)
    for l in open(p, encoding='latin1'):
        try:
            e = json.loads(l)
        except ValueError:
            continue
        if 'case' in e:
            case = str(e['case'])
        elif 'connlog' in e:
            connlog = e['connlog']
        elif 'connect' in e:
            w[case].append('<connect %s :%s>' % (cid(e['conn']), e['connect']))
        elif 'cmd' in e:
            cmd = list(e['cmd'])
            # the liveness check of a pooled pconnect() connection: "ECHO phpredis:<uniqid>"
            if len(cmd) == 2 and cmd[0] == 'ECHO' and cmd[1].startswith('phpredis:'):
                cmd[1] = 'phpredis:<uniqid>'
            text = ' '.join(json.dumps(a)[1:-1] if a and ' ' not in a else json.dumps(a) for a in cmd)
            w[case].append(('%s: ' % cid(e['conn']) if connlog else '') + text)
    return w
po, ro = outs(base + '.php.out'), outs(base + '.rs.out')
ro = collections.OrderedDict((k, v.replace('8161', '8160').replace('8261', '8260').replace('8361', '8360')) for k, v in ro.items())
pw, rw = wire(base + '.php.log'), wire(base + '.rs.log')
ok = diff = 0; shown = 0
for n in list(po) + [k for k in ro if k not in po]:
    a, b = po.get(n), ro.get(n)
    if n != '?' and a is not None and a.split(' ', 1)[1].startswith('@'):
        continue
    wa, wb = pw.get(n, []), rw.get(n, [])
    if a == b and wa == wb:
        ok += 1
        continue
    diff += 1
    if verbose or shown < 40:
        shown += 1
        print('DIFF %s' % n)
        if a != b:
            print('  php: %s' % a)
            print('  rs:  %s' % b)
        if wa != wb:
            print('  php wire: %s' % ' | '.join(wa))
            print('  rs wire:  %s' % ' | '.join(wb))
print('%s: OK %d, DIFF %d' % (base.rsplit('/', 1)[-1], ok, diff))
open(base + '.sum', 'w').write('%d %d\n' % (ok, diff))
PY
    read o d < "$OUT/$name.sum"
    TOTAL_OK=$((TOTAL_OK+o)); TOTAL_DIFF=$((TOTAL_DIFF+d))
done
echo "outputs in $OUT"
echo "redis: OK $TOTAL_OK, DIFF $TOTAL_DIFF"
