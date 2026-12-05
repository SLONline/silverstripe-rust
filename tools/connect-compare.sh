#!/bin/zsh
# ORM\Connect PHP vs Rust: tools/connect-cases.txt on a fresh DB ss_rust_orm_conn (PHP first, then Rust).
source ${0:A:h}/env.sh
cd $ROOT
FILE=${1:-tools/connect-cases.txt}
T=$(mktemp -d)
DB=ss_rust_orm_conn
reset() { $MYSQL -e "DROP DATABASE IF EXISTS \`$DB\`; CREATE DATABASE \`$DB\` CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci" 2>/dev/null }
reset; SS_DATABASE_NAME=$DB perl -e "alarm 120; exec @ARGV" $PHPDIR/php -c "$INI" tools/connect-php.php < $FILE > $T/p 2>&1
reset; SS_BASE_PATH=$SS_PHP SS_DATABASE_NAME=$DB perl -e "alarm 120; exec @ARGV" ./target/release/ss-rust connect-cases < $FILE > $T/r 2>&1
$MYSQL -e "DROP DATABASE IF EXISTS \`$DB\`" 2>/dev/null
python3 - $T/p $T/r <<'PY'
import sys, re
def blocks(f):
    out=[]; cur=None
    # PHP E_WARNING from OpenSSL/mysqlnd on a failed SSL connection (library text, Rust only returns the exception)
    txt=re.sub(r'\n+Warning: mysqli::real_connect\(\):.*?on line \d+', '', open(f, errors='replace').read(), flags=re.S)
    for l in txt.split('\n'):
        if l.startswith('> '):
            cur=[l]; out.append(cur)
        elif cur is not None: cur.append(l)
    return out
p=blocks(sys.argv[1]); r=blocks(sys.argv[2])
ok=bad=0
for i,b in enumerate(p):
    rb=r[i] if i<len(r) else ['(missing)']
    if b==rb: ok+=1
    else:
        bad+=1; print('=== DIFF', b[0]); print('--- php'); print('\n'.join(b[1:]).rstrip()); print('+++ rust'); print('\n'.join(rb[1:]).rstrip())
print(f'connect: OK {ok}, DIFF {bad}')
PY
rm -rf $T
