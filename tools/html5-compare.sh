#!/bin/bash
# Compare masterminds/html5: PHP tools/html5-php.php vs `cargo run -p masterminds-html5 --example html5-cases`
# (tools/html5-cases.txt): HTML5::saveHTML(), getErrors() and libxml saveHTML() with disable_html_ns.
FILE=${1:-tools/html5-cases.txt}
source "$(dirname "$0")/env.sh"; PHPBIN=$PHPDIR/php
cd "$(dirname "$0")/.."
TMP=$(mktemp -d)
"$PHPBIN" tools/html5-php.php "$FILE" > $TMP/php.txt
cargo run -q --release -p masterminds-html5 --example html5-cases -- "$FILE" > $TMP/rs.txt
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
print('html5: OK %d, DIFF %d' % (ok, bad))
PY
rm -rf $TMP
