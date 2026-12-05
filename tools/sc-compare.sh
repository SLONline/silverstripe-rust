#!/bin/bash
# Compares ShortcodeParser (mode parse) or HTMLValue (mode roundtrip) PHP vs Rust for each input in the file (separated by a ---- line).
MODE=${1:-parse}; FILE=${2:-tools/sc-cases.txt}
source "$(dirname "$0")/env.sh"; PHPBIN=$PHPDIR/php
cd "$(dirname "$0")/.."
ok=0; bad=0
python3 -c "
import sys
for i,c in enumerate(open('$FILE').read().split('\n----\n')):
    open('/tmp/sc-case-%03d'%i,'w').write(c)
"
for f in /tmp/sc-case-*; do
  p=$(SS_DATABASE_NAME=$TEST_DB "$PHPBIN" -c "$INI" tools/shortcode-php.php $MODE < $f; echo x)
  r=$(SS_BASE_PATH=$SS_PHP SS_DATABASE_NAME=$TEST_DB ./target/release/ss-rust $([ $MODE = parse ] && echo shortcode || echo roundtrip) < $f; echo x)
  if [ "$p" == "$r" ]; then ok=$((ok+1)); else bad=$((bad+1)); echo "=== DIFF $(cat $f | head -c 200)"; echo "PHP: ${p%x}"; echo "RS : ${r%x}"; fi
done
rm -f /tmp/sc-case-*
echo "OK $ok, DIFF $bad"
