#!/bin/zsh
# Compare the rest of egulias/email-validator (MessageIDValidation, MultipleValidationWithAnd, SpoofCheckValidation,
# DNSCheckValidation over tools/egulias-dns-table.json) with PHP on random inputs (tools/egulias-extra-gen.py).
source ${0:A:h}/env.sh
cd $ROOT
N=${1:-20000}  # number of random inputs; $2 = seed
TMP=$(mktemp -d)
python3 tools/egulias-extra-gen.py $N ${2:-5} > $TMP/in.txt
$PHPDIR/php -c "$INI" tools/egulias-extra-php.php $TMP/in.txt tools/egulias-dns-table.json > $TMP/php.txt
EXTRA_IN=$TMP/in.txt EXTRA_DNS=$ROOT/tools/egulias-dns-table.json EXTRA_OUT=$TMP/rs.txt cargo test -q --release -p egulias-email-validator --test compare_extra_php -- --ignored > /dev/null 2>&1
python3 - $TMP/in.txt $TMP/php.txt $TMP/rs.txt <<'PY'
import sys, json
inp = open(sys.argv[1]).read().split('\n')
php = open(sys.argv[2], encoding='utf-8', errors='replace').read().split('\n')
rs = open(sys.argv[3], encoding='utf-8', errors='replace').read().split('\n')
ok = bad = 0
shown = 0
for i, (p, r) in enumerate(zip(php, rs)):
    if not p and not r:
        continue
    pj, rj = json.loads(p), json.loads(r) if r else None
    if pj == rj:
        ok += 1
        continue
    bad += 1
    if shown < 15:
        shown += 1
        print('=== DIFF', inp[i - 1] if i else 'empty')
        if isinstance(pj, dict) and isinstance(rj, dict):
            for k in pj:
                if pj[k] != rj.get(k):
                    print(' ', k, 'php', json.dumps(pj[k], ensure_ascii=False)[:300])
                    print(' ', k, 'rs ', json.dumps(rj.get(k), ensure_ascii=False)[:300])
        else:
            print(' php', p[:300]); print(' rs ', r[:300])
if len(php) != len(rs):
    print('lines: php', len(php), 'rust', len(rs))
print('egulias-extra: OK %d, DIFF %d' % (ok, bad))
PY
rm -rf $TMP
