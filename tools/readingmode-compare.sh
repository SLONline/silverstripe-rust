#!/bin/zsh
# silverstripe/versioned ReadingMode (toDataQueryParams, fromDataQueryParams, fromQueryString, toQueryString,
# validateStage) and Versioned::get_stage()/current_archived_date()/current_archived_stage() of the reading mode:
# PHP vs `ss-rust readingmode` over tools/readingmode-cases.json.
source ${0:A:h}/env.sh
cd $ROOT
T=$(mktemp -d)
f=$ROOT/tools/readingmode-cases.json
SS_PHP=${SS_PHP:-$(cd "$ROOT/../.." && pwd)/ss-php}
[ -d "$SS_PHP" ] || SS_PHP=$(cd "$ROOT/.." && pwd)/ss-php
SS_PHP=$SS_PHP $PHPDIR/php -c "$INI" tools/readingmode-php.php $f > $T/p
./target/release/ss-rust readingmode $f > $T/r
python3 - $f $T/p $T/r <<'PY' > $T/o
import json, sys
cases = json.load(open(sys.argv[1]))
p = open(sys.argv[2]).read().splitlines(); r = open(sys.argv[3]).read().splitlines()
for i, k in enumerate(cases):
    a = json.loads(p[i]) if i < len(p) else None; b = json.loads(r[i]) if i < len(r) else None
    print(("OK   " if a == b else "DIFF ") + json.dumps(k) + ("" if a == b else f"\n  php {p[i] if i < len(p) else None}\n  rs  {r[i] if i < len(r) else None}"))
PY
grep -A2 '^DIFF' $T/o | head -40
echo "OK $(grep -c '^OK' $T/o), DIFF $(grep -c '^DIFF' $T/o)"
rm -rf $T
