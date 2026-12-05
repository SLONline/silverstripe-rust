#!/bin/zsh
# donatj/phpuseragentparser: PHP vs `ss-rust useragent` over the library's user agent corpus (tests/user_agents.dist.json,
# 394 strings) and our own additions (tools/useragent-extra.json).
source ${0:A:h}/env.sh
cd $ROOT
T=$(mktemp -d); ok=0; bad=0
for f in $SS_PHP/vendor/donatj/phpuseragentparser/tests/user_agents.dist.json $ROOT/tools/useragent-extra.json; do
  $PHPDIR/php -c "$INI" tools/useragent-php.php $f > $T/p
  ./target/release/ss-rust useragent $f > $T/r
  python3 - $f $T/p $T/r <<'PY' > $T/o
import json, sys
keys = list(json.load(open(sys.argv[1])))
p = open(sys.argv[2]).read().splitlines(); r = open(sys.argv[3]).read().splitlines()
for i, k in enumerate(keys):
    a = p[i] if i < len(p) else None; b = r[i] if i < len(r) else None
    print(("OK   " if a == b else "DIFF ") + json.dumps(k) + ("" if a == b else f"\n  php {a}\n  rs  {b}"))
PY
  grep -A2 '^DIFF' $T/o | head -30
  ok=$((ok + $(grep -c '^OK' $T/o))); bad=$((bad + $(grep -c '^DIFF' $T/o)))
done
echo "OK $ok, DIFF $bad"
rm -rf $T
