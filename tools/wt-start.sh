#!/bin/zsh
# Starts PHP (nginx + php-cgi, slot DB) and Rust (cargo build --release) for this worktree.
# In the main checkout (no .wt.env) it only restarts Rust on :8083 against ss_rust_test.
source ${0:A:h}/env.sh
cd $ROOT
mkdir -p $ROOT/out
for p in ${MAIL_PHP_PORT}:php ${MAIL_RS_PORT}:rust; do
  lsof -nP -iTCP:${p%%:*} -sTCP:LISTEN >/dev/null || { nohup python3 $ROOT/tools/mail-sink.py ${p%%:*} $MAIL_DIR/${p##*:} > $ROOT/out/mail-sink-${p##*:}.log 2>&1 & echo $! > $ROOT/out/mail-sink-${p##*:}.pid; }
done
if [ -n "$SLOT" ]; then
  C=$PHP_SERVER/nginx-wt$SLOT.conf
  sed -e "s/127.0.0.1:8082/127.0.0.1:$PHP_PORT/; s/127.0.0.1:9086/127.0.0.1:$FCGI_PORT/; s/nginx-test/nginx-wt$SLOT/g; s|tmp/t-|tmp/wt$SLOT-|g" \
    $PHP_SERVER/nginx-test.conf > $C
  if ! lsof -nP -iTCP:$FCGI_PORT -sTCP:LISTEN >/dev/null; then
    MAILER_DSN=smtp://127.0.0.1:$MAIL_PHP_PORT SS_DATABASE_NAME=$TEST_DB PHP_FCGI_CHILDREN=4 PHP_FCGI_MAX_REQUESTS=0 nohup $PHPDIR/php-cgi -c "$INI" \
      -d opcache.enable=1 -d opcache.validate_timestamps=1 -b 127.0.0.1:$FCGI_PORT > $PHP_SERVER/logs/php-cgi-wt$SLOT.log 2>&1 &
    echo $! > $PHP_SERVER/tmp/php-cgi-wt$SLOT.pid
  fi
  lsof -nP -iTCP:$PHP_PORT -sTCP:LISTEN >/dev/null || /Applications/MAMP/Library/sbin/nginx -p $PHP_SERVER -c $C
fi
cargo build --release || exit 1
[ -f out/rust.pid ] && kill $(cat out/rust.pid) 2>/dev/null
lsof -tnP -iTCP:$RS_PORT -sTCP:LISTEN | xargs kill 2>/dev/null; sleep 0.5
MAILER_DSN=smtp://127.0.0.1:$MAIL_RS_PORT SS_BASE_PATH=$SS_PHP SS_DATABASE_NAME=$TEST_DB LISTEN=127.0.0.1:$RS_PORT nohup ./target/release/ss-rust > out/rust.log 2>&1 &
echo $! > out/rust.pid
sleep 1
echo "PHP $PHP_URL  Rust $RS_URL  DB $TEST_DB"
