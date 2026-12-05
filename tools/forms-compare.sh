#!/bin/bash
# Compare the rendering of form fields and forms PHP (tools/forms-php.php) vs Rust (ss-rust forms-cases)
# for the cases in tools/forms-cases.json; prints the differences per case. SS_RUST_BIN = another binary (e.g. debug).
FILE=${1:-tools/forms-cases.json}
source "$(dirname "$0")/env.sh"; PHPBIN=$PHPDIR/php
cd "$(dirname "$0")/.."
BIN=${SS_RUST_BIN:-./target/release/ss-rust}
TMP=$(mktemp -d)
SS_BASE_URL=http://127.0.0.1 SS_DATABASE_NAME=$TEST_DB "$PHPBIN" -c "$INI" tools/forms-php.php "$FILE" > $TMP/php.txt
SS_BASE_PATH=$SS_PHP SS_DATABASE_NAME=$TEST_DB $BIN forms-cases "$FILE" > $TMP/rs.txt
python3 - "$TMP/php.txt" "$TMP/rs.txt" <<'PY'
import sys, difflib, re
def cases(p):
    out, name = {}, None
    for line in re.sub(r'SudoModePasswordField-[0-9a-f]{13}', 'SudoModePasswordField-UNIQID', open(p, encoding='utf-8', errors='replace').read()).split('\n'):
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
    for l in list(difflib.unified_diff(lines, rs.get(name, []), 'php', 'rust', lineterm='', n=1))[:30]:
        print(l[:400])
print('OK %d, DIFF %d' % (ok, bad))
PY
rm -rf $TMP
