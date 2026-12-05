#!/bin/zsh
# DataObjectSchema + DataList::eagerLoad()/EagerLoadedList, PHP vs Rust: tools/schema-cases.txt on the test DB
# (read only), PHP tools/schema-php.php and Rust `ss-rust schema-cases`, compared per `> command` block.
source ${0:A:h}/env.sh
cd $ROOT
FILE=${1:-tools/schema-cases.txt}
T=$(mktemp -d)
SS_DATABASE_NAME=$TEST_DB perl -e "alarm 120; exec @ARGV" $PHPDIR/php -c "$INI" tools/schema-php.php < $FILE > $T/p 2>&1
SS_BASE_PATH=$SS_PHP SS_DATABASE_NAME=$TEST_DB perl -e "alarm 120; exec @ARGV" ./target/release/ss-rust schema-cases < $FILE > $T/r 2>&1
python3 - $T/p $T/r <<'PY'
import sys
def blocks(f):
    out=[]; cur=None
    for l in open(f, errors='replace').read().split('\n'):
        if l.startswith('> '):
            cur=[l]; out.append(cur)
        elif cur is not None: cur.append(l)
    return out
p=blocks(sys.argv[1]); r={b[0]: b for b in blocks(sys.argv[2])}
ok=bad=0
for b in p:
    rb=r.get(b[0], [b[0], '(missing)'])
    if b==rb: ok+=1
    else:
        bad+=1; print('=== DIFF', b[0]); print('--- php'); print('\n'.join(b[1:]).rstrip()[:3000]); print('+++ rust'); print('\n'.join(rb[1:]).rstrip()[:3000])
print(f'schema: OK {ok}, DIFF {bad}')
PY
rm -rf $T
