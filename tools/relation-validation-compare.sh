#!/bin/zsh
# RelationValidationService: PHP vs Rust (validateRelations, inspectClasses of every DataObject class)
source "${0:A:h}/env.sh"
OUT=out/relation-validation; mkdir -p $OUT
SS_DATABASE_NAME=$TEST_DB "$PHPDIR/php" -c "$INI" tools/relation-validation-php.php "$SS_PHP" > $OUT/php.txt 2>&1
SS_BASE_PATH=$SS_PHP SS_DATABASE_NAME=$TEST_DB ./target/release/ss-rust relation-validation > $OUT/rust.txt 2>&1
if diff -u $OUT/php.txt $OUT/rust.txt > $OUT/diff.txt; then
  echo "relation-validation: OK ($(wc -l < $OUT/php.txt | tr -d ' ') lines)"
else
  cat $OUT/diff.txt | head -40; echo "relation-validation: DIFF"
fi
