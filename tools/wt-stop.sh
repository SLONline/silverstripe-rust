#!/bin/zsh
# Stops this worktree's servers (slot PHP and Rust).
source ${0:A:h}/env.sh
cd $ROOT
[ -f out/rust.pid ] && kill $(cat out/rust.pid) 2>/dev/null && rm out/rust.pid
for s in php rust; do [ -f out/mail-sink-$s.pid ] && kill $(cat out/mail-sink-$s.pid) 2>/dev/null && rm out/mail-sink-$s.pid; done
if [ -n "$SLOT" ]; then
  /Applications/MAMP/Library/sbin/nginx -p $PHP_SERVER -c $PHP_SERVER/nginx-wt$SLOT.conf -s stop 2>/dev/null
  [ -f $PHP_SERVER/tmp/php-cgi-wt$SLOT.pid ] && kill $(cat $PHP_SERVER/tmp/php-cgi-wt$SLOT.pid) && rm $PHP_SERVER/tmp/php-cgi-wt$SLOT.pid
fi
echo "stopped"
