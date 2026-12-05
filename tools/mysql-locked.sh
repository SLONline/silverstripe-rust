#!/bin/bash
# mysql client that serialises DDL (CREATE/DROP DATABASE) and dump imports across worktrees:
# concurrent DDL while copying databases from several threads crashed MySQL 8 (InnoDB assertion).
# Ordinary queries (-e without DATABASE) run without the lock.
BIN=/usr/local/opt/mysql@8.0/bin/mysql
lock=0
has_e=0
for a in "$@"; do
  [[ $a == -e || $a == --execute* ]] && has_e=1
  [[ $a == *DATABASE* || $a == *database* ]] && lock=1
done
[[ $has_e == 0 && ! -t 0 ]] && lock=1
if [[ $lock == 1 ]]; then
  exec /usr/bin/lockf -t 900 /tmp/ss-rust-mysql-ddl.lock "$BIN" "$@"
fi
exec "$BIN" "$@"
