#!/bin/bash
# Compare DBField classes (ORM\FieldType): PHP tools/dbfield-class/fixture.php vs `ss-rust dbfield-class`.
FILE=${1:-tools/dbfield-class/cases.txt}
source "$(dirname "$0")/../env.sh"; PHPBIN=$PHPDIR/php
cd "$(dirname "$0")/../.."
BIN=${SS_RUST_BIN:-./target/debug/ss-rust}
TMP=$(mktemp -d)
SS_BASE_URL=http://127.0.0.1 SS_DATABASE_NAME=$TEST_DB "$PHPBIN" -c "$INI" tools/dbfield-class/fixture.php "$FILE" > $TMP/php.txt
SS_BASE_PATH=$SS_PHP SS_DATABASE_NAME=$TEST_DB $BIN dbfield-class "$FILE" > $TMP/rs.txt
python3 - "$TMP/php.txt" "$TMP/rs.txt" <<'PY'
import sys, json
def cases(p):
    out, name = {}, None
    for line in open(p, encoding='utf-8', errors='replace').read().split('\n'):
        if line.startswith('=== '):
            name = line[4:]
        elif name is not None and line:
            try:
                out[name] = json.loads(line)
            except Exception:
                out[name] = [['RAW', line]]
            name = None
    return out
php, rs = cases(sys.argv[1]), cases(sys.argv[2])
ok = bad = 0
for name, items in php.items():
    r = rs.get(name, [])
    diffs = []
    for i, (k, v) in enumerate(items):
        x = r[i] if i < len(r) else [k, '<missing>']
        if x != [k, v]:
            diffs.append((k, v, x[1] if x[0] == k else x))
    if not diffs:
        ok += 1
        continue
    bad += 1
    print('=== DIFF', name)
    for k, p, x in diffs[:12]:
        print('  %s\n    php:  %s\n    rust: %s' % (k, json.dumps(p, ensure_ascii=False)[:400], json.dumps(x, ensure_ascii=False)[:400]))
print('dbfield-class: OK %d, DIFF %d' % (ok, bad))
PY
rm -rf $TMP
