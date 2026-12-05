#!/bin/zsh
# Requirements_Backend (combined files, includeInHTML, includeInResponse): PHP vs Rust for tools/requirements-cases.json
source "${0:A:h}/env.sh"
OUT=out/requirements; mkdir -p $OUT
SS_DATABASE_NAME=$TEST_DB "$PHPDIR/php" -c "$INI" tools/requirements-php.php tools/requirements-cases.json > $OUT/php.txt 2>&1
SS_BASE_PATH=$SS_PHP SS_DATABASE_NAME=$TEST_DB ./target/release/ss-rust requirements-cases tools/requirements-cases.json > $OUT/rust.txt 2>&1
if diff -u $OUT/php.txt $OUT/rust.txt > $OUT/diff.txt; then
  echo "requirements: OK ($(grep -c '^===' $OUT/php.txt) cases)"
else
  head -60 $OUT/diff.txt; echo "requirements: DIFF"
fi
