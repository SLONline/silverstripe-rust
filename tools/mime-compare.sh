#!/bin/zsh
# MimeUploadValidator PHP vs Rust: sample files (tools/mime-corpus.py, or another directory given as argument)
# through Injector Upload_Validator (tools/mime-php.php) and `ss-rust mime`; compares line by line.
source ${0:A:h}/env.sh
cd $ROOT
T=$(mktemp -d)
DIR=${1:-$T/corpus}
[[ -z $1 ]] && python3 tools/mime-corpus.py $DIR
SS_PHP=$SS_PHP $PHPDIR/php -c "$INI" tools/mime-php.php $DIR > $T/php 2>&1
SS_BASE_PATH=$SS_PHP ./target/release/ss-rust mime $DIR > $T/rs 2>&1
diff $T/php $T/rs
echo "OK $(comm -12 <(sort $T/php) <(sort $T/rs) | wc -l | tr -d ' '), DIFF $(comm -23 <(sort $T/php) <(sort $T/rs) | wc -l | tr -d ' ')"
rm -rf $T
