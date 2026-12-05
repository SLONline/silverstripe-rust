#!/bin/zsh
# Compare php-igbinary (igbinary_serialize / igbinary_unserialize) with the igbinary extension in PHP on
# random values (tools/igbinary-gen.php). Arguments: number of values, seed.
source ${0:A:h}/env.sh
cd $ROOT
TMP=$(mktemp -d)
$PHPDIR/php -c "$INI" -d error_reporting=0 -d memory_limit=-1 tools/igbinary-gen.php ${1:-3000} ${2:-1} > $TMP/in.txt
IGBINARY_IN=$TMP/in.txt cargo test -q --release -p php-igbinary --test compare_php same_as_php -- --ignored --nocapture 2>&1 | grep -E "^(===|  )|igbinary:"
rm -rf $TMP
