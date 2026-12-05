#!/bin/zsh
# SSViewer API (get_templates_by_class, themes, rewrite_hash_links, getBaseTag, MissingTemplateException,
# SSViewerTestState): PHP vs Rust
source "${0:A:h}/env.sh"
OUT=out/ssviewer; mkdir -p $OUT
SS_DATABASE_NAME=$TEST_DB "$PHPDIR/php" -c "$INI" tools/ssviewer-php.php > $OUT/php.txt 2>&1
SS_BASE_PATH=$SS_PHP SS_DATABASE_NAME=$TEST_DB ./target/release/ss-rust ssviewer-cases > $OUT/rust.txt 2>&1
if diff -u $OUT/php.txt $OUT/rust.txt > $OUT/diff.txt; then
  echo "ssviewer: OK ($(wc -l < $OUT/php.txt | tr -d ' ') lines)"
else
  head -60 $OUT/diff.txt; echo "ssviewer: DIFF"
fi
