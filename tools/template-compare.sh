#!/bin/bash
# Compares SSTemplateParser/SSTemplateEngine/ScopeManager: PHP tools/template-php.php vs `ss-rust template-cases` (tools/template-cases.txt).
FILE=${1:-tools/template-cases.txt}
source "$(dirname "$0")/env.sh"; PHPBIN=$PHPDIR/php
cd "$(dirname "$0")/.."
BIN=${SS_RUST_BIN:-./target/release/ss-rust}
TMP=$(mktemp -d)
SS_BASE_URL=http://127.0.0.1 SS_DATABASE_NAME=$TEST_DB "$PHPBIN" -c "$INI" tools/template-php.php "$FILE" > $TMP/php.txt
SS_BASE_PATH=$SS_PHP SS_DATABASE_NAME=$TEST_DB $BIN template-cases "$FILE" > $TMP/rs.txt
python3 - "$TMP/php.txt" "$TMP/rs.txt" <<'PY'
import sys, difflib
def cases(p):
    out, name = {}, None
    for line in open(p, encoding='utf-8', errors='replace').read().split('\n'):
        if line.startswith('=== '):
            name = line[4:]; out[name] = []
        elif name is not None:
            out[name].append(line)
    return out
php, rs = cases(sys.argv[1]), cases(sys.argv[2])
ok = bad = 0
for name, lines in php.items():
    if rs.get(name) == lines:
        ok += 1
        continue
    bad += 1
    print('=== DIFF', name)
    for l in list(difflib.unified_diff(lines, rs.get(name, []), 'php', 'rust', lineterm='', n=0))[:20]:
        print(l[:600])
print('template: OK %d, DIFF %d' % (ok, bad))
PY
rm -rf $TMP
