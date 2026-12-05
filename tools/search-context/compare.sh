#!/bin/bash
# Compares SearchContext: PHP tools/search-context/fixture.php vs `ss-rust search-context`.
FILE=${1:-tools/search-context/cases.txt}
source "$(dirname "$0")/../env.sh"; PHPBIN=$PHPDIR/php
cd "$(dirname "$0")/../.."
BIN=${SS_RUST_BIN:-./target/debug/ss-rust}
TMP=$(mktemp -d)
SS_BASE_URL=http://127.0.0.1 SS_DATABASE_NAME=$TEST_DB "$PHPBIN" -c "$INI" tools/search-context/fixture.php "$FILE" > $TMP/php.txt
SS_BASE_PATH=$SS_PHP SS_DATABASE_NAME=$TEST_DB $BIN search-context "$FILE" > $TMP/rs.txt
python3 - "$TMP/php.txt" "$TMP/rs.txt" <<'PY'
import sys, json, re
def cases(p):
    out, name = {}, None
    for line in open(p, encoding='utf-8', errors='replace').read().split('\n'):
        if line.startswith('=== '):
            name = line[4:]
        elif name is not None and line:
            try:
                # a PHP error's `, called in <file> on line <n>` is not part of the message
                out[name] = json.loads(re.sub(r', called in [^"]*? on line \d+', '', line))
            except Exception:
                out[name] = [['RAW', line]]
            name = None
    return out
php, rs = cases(sys.argv[1]), cases(sys.argv[2])
ok = bad = 0
for name, v in php.items():
    if rs.get(name) == v:
        ok += 1
        continue
    bad += 1
    print('=== DIFF', name)
    print('    php:  %s\n    rust: %s' % (json.dumps(v)[:400], json.dumps(rs.get(name))[:400]))
print('search-context: OK %d, DIFF %d' % (ok, bad))
PY
rm -rf $TMP
