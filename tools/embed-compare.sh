#!/bin/zsh
# [embed] shortcode (EmbedShortcodeProvider) and EmbedContainer: PHP vs Rust for tools/embed-cases.json
source "${0:A:h}/env.sh"
OUT=out/embed; mkdir -p $OUT
SS_DATABASE_NAME=$TEST_DB "$PHPDIR/php" -c "$INI" tools/embed-php.php tools/embed-cases.json > $OUT/php.txt 2>&1
SS_BASE_PATH=$SS_PHP SS_DATABASE_NAME=$TEST_DB ./target/release/ss-rust embed-cases tools/embed-cases.json > $OUT/rust.txt 2>&1
if diff -u $OUT/php.txt $OUT/rust.txt > $OUT/diff.txt; then
  echo "embed: OK ($(grep -c '^===' $OUT/php.txt) cases)"
else
  head -60 $OUT/diff.txt; echo "embed: DIFF"
fi
