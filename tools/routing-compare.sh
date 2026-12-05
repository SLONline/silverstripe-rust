#!/bin/zsh
# RequestHandler PHP vs Rust: for each RequestHandler class and URL: findAction() (url_handlers),
# action, hasAction() and checkAccessAction() for an anonymous visitor (allowed_actions).
source ${0:A:h}/env.sh
cd $ROOT
T=$(mktemp -d)
C=$ROOT/tools/routing-compare
SS_DATABASE_NAME=$TEST_DB $PHPDIR/php -c "$INI" $C/routing.php $C/urls.txt > $T/php.jsonl || exit 1
SS_ROUTING_PHP=$T/php.jsonl SS_ROUTING_DUMP=$T/rust.jsonl \
  cargo test --release -q -p silverstripe-framework --lib -- --ignored dump_routing 2>&1 | grep -E "panicked" -A3
python3 $C/compare.py $T/php.jsonl $T/rust.jsonl
rm -rf $T
