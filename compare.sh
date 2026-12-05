#!/bin/zsh
# Byte-for-byte comparison of PHP (:8080) and Rust (:8081) output for a list of URLs.
PHP=${PHP:-http://127.0.0.1:8080}
RS=${RS:-http://127.0.0.1:8081}
T=$(mktemp -d)
ok=0; bad=0
for u in "$@"; do
  # status + raw Location header (not absolutized by curl)
  curl -s -o $T/p -D $T/ph -w "%{http_code}" "$PHP$u" > $T/ps; grep -i '^location:' $T/ph | tr -d '\r' | sed 's/^[^:]*: */ /' >> $T/ps
  curl -s -H "Host: ${PHP#http://}" -o $T/r -D $T/rh -w "%{http_code}" "$RS$u" > $T/rs; grep -i '^location:' $T/rh | tr -d '\r' | sed 's/^[^:]*: */ /' >> $T/rs
  if cmp -s $T/p $T/r && cmp -s $T/ps $T/rs; then echo "OK    $(cat $T/ps) $u"; ok=$((ok+1));
  else echo "DIFF  php=$(cat $T/ps) rust=$(cat $T/rs) $u"; diff $T/p $T/r | head -10; bad=$((bad+1)); fi
done
echo "total: $ok OK, $bad DIFF"; rm -rf $T
[ $bad -eq 0 ]
