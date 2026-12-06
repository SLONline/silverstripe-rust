#!/bin/bash
# Compare the libxml2 HTML parser port of ezyang/htmlpurifier (DOMLex) with PHP DOMDocument::loadHTML:
# tools/htmlpurifier/libxml-dom-php.php vs `cargo run -p ezyang-htmlpurifier --example libxml-dom` on
# tools/htmlpurifier-libxml-cases.txt (or the file given). Prints `libxml: OK n, DIFF m`.
FILE=${1:-tools/htmlpurifier-libxml-cases.txt}
source "$(dirname "$0")/env.sh"; PHPBIN=$PHPDIR/php
cd "$(dirname "$0")/.."
TMP=$(mktemp -d)
cargo build -q --release -p ezyang-htmlpurifier --example libxml-dom || exit 1
"$PHPBIN" tools/htmlpurifier/libxml-dom-php.php "$FILE" > $TMP/php.txt
target/release/examples/libxml-dom "$FILE" > $TMP/rs.txt
python3 - "$TMP" <<'PY'
import sys
def cases(p):
    out, name = {}, None
    for line in open(p, encoding='utf-8', errors='replace').read().split('\n'):
        if line.startswith('=== '):
            name = line[4:]; out[name] = []
        elif name is not None and line:
            out[name].append(line)
    return out
php, rs = cases(sys.argv[1] + '/php.txt'), cases(sys.argv[1] + '/rs.txt')
ok = bad = 0
for name, lines in php.items():
    if rs.get(name) == lines:
        ok += 1
        continue
    bad += 1
    a, b = '\n'.join(lines), '\n'.join(rs.get(name, []))
    i = next((k for k in range(min(len(a), len(b))) if a[k] != b[k]), min(len(a), len(b)))
    print('=== DIFF %s' % name[:300])
    print('  php:  ...%s' % a[max(0, i - 80):i + 120])
    print('  rust: ...%s' % b[max(0, i - 80):i + 120])
print('libxml: OK %d, DIFF %d' % (ok, bad))
PY
rm -rf $TMP
