#!/bin/bash
# Compare ezyang/htmlpurifier: PHP tools/htmlpurifier/purify-php.php vs `cargo run -p ezyang-htmlpurifier
# --example purify-cases` on tools/htmlpurifier-cases.txt (or the file given), every case once per lexer
# (LEXERS, default "DirectLex DOMLex"). The PHP library comes from $HTMLPURIFIER_LIB
# (default: scratch-purifier/htmlpurifier/library next to ss-php).
FILE=${1:-tools/htmlpurifier-cases.txt}
LEXERS=${LEXERS:-DirectLex DOMLex}
source "$(dirname "$0")/env.sh"; PHPBIN=$PHPDIR/php
cd "$(dirname "$0")/.."
TMP=$(mktemp -d)
cargo build -q --release -p ezyang-htmlpurifier --example purify-cases || exit 1
for L in $LEXERS; do
    "$PHPBIN" tools/htmlpurifier/purify-php.php "$FILE" "$L" > $TMP/php-$L.txt
    target/release/examples/purify-cases "$FILE" "$L" > $TMP/rs-$L.txt
done
python3 - "$TMP" $LEXERS <<'PY'
import sys, difflib
def cases(p):
    out, name = {}, None
    for line in open(p, encoding='utf-8', errors='replace').read().split('\n'):
        if line.startswith('=== '):
            name = line[4:]; out[name] = []
        elif name is not None:
            out[name].append(line)
    return out
ok = bad = 0
for lexer in sys.argv[2:]:
    php, rs = cases('%s/php-%s.txt' % (sys.argv[1], lexer)), cases('%s/rs-%s.txt' % (sys.argv[1], lexer))
    for name, lines in php.items():
        if rs.get(name) == lines:
            ok += 1
            continue
        bad += 1
        print('=== DIFF [%s] %s' % (lexer, name[:300]))
        for l in list(difflib.unified_diff(lines, rs.get(name, []), 'php', 'rust', lineterm='', n=0))[:20]:
            print(l[:600])
print('htmlpurifier: OK %d, DIFF %d' % (ok, bad))
PY
rm -rf $TMP
