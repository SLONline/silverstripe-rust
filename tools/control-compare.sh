#!/bin/zsh
# Control PHP vs Rust: Director (URL and host functions), Controller::join_links/normaliseTrailingSlash,
# parse_url, HTTPRequest (URL, extension, match() of patterns with shift).
source ${0:A:h}/env.sh
cd $ROOT
T=$(mktemp -d)
C=$ROOT/tools/control-compare
SS_DATABASE_NAME=$TEST_DB $PHPDIR/php -c "$INI" $C/control.php $C/urls.txt $C/patterns.txt > $T/php.jsonl || exit 1
SS_CONTROL_URLS=$C/urls.txt SS_CONTROL_PATTERNS=$C/patterns.txt SS_CONTROL_DUMP=$T/rust.jsonl \
  cargo test --release -q -p silverstripe-framework --lib -- --ignored dump_control 2>&1 | grep -E "panicked" -A3
python3 $C/compare.py $T/php.jsonl $T/rust.jsonl
rm -rf $T
