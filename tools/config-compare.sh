#!/bin/zsh
# Config and Injector PHP vs Rust: the whole core config (private statics + YAML, getAll() and get() through
# middlewares for every class), Injector service specs and module order after kernel boot().
source ${0:A:h}/env.sh
cd $ROOT
T=$(mktemp -d)
SS_DATABASE_NAME=$TEST_DB $PHPDIR/php -c "$INI" tools/config-compare/config.php > $T/full_php.json || exit 1
SS_DATABASE_NAME=$TEST_DB $PHPDIR/php -c "$INI" tools/config-compare/injector.php $T/inj_names.txt > $T/inj_php.json || exit 1
SS_CONFIG_FULL_DUMP=$T/full_rust.json SS_INJECTOR_NAMES=$T/inj_names.txt SS_INJECTOR_DUMP=$T/inj_rust.json \
SS_KERNEL_MODULES=$(SS_DATABASE_NAME=$TEST_DB $PHPDIR/php -c "$INI" -r 'chdir(getenv("SS_PHP")); require "vendor/autoload.php"; $k = new SilverStripe\Core\CoreKernel(BASE_PATH); $k->boot(false); echo json_encode(array_values(array_map(fn($m) => $m->getName(), SilverStripe\Core\Manifest\ModuleLoader::inst()->getManifest()->getModules())));') \
  cargo test --release -q -p silverstripe-framework --lib -- --ignored --test-threads=1 dump_full_config dump_service_specs boot_sorts_modules 2>&1 | grep -E "test result|panicked|left|right"
python3 tools/config-compare/compare_config.py $T | grep -v "^probe "
python3 -c "
import json,sys
p=json.load(open('$T/inj_php.json')); r=json.load(open('$T/inj_rust.json'))
bad=[k for k in p if p[k]!=r.get(k)]
print('injector: OK', len(p)-len(bad), 'DIFF', len(bad))
for k in bad[:10]: print(' ', k, json.dumps(p[k])[:200], '||', json.dumps(r.get(k))[:200])
"
rm -rf $T
# URLSegmentFilter / FileNameFilter / FolderNameFilter (default_replacements from config, PCRE → Rust)
T=$(mktemp -d)
SS_DATABASE_NAME=$TEST_DB $PHPDIR/php -c "$INI" tools/config-compare/filters.php $ROOT/tools/config-compare/filter_cases.txt > $T/php.jsonl || exit 1
SS_FILTER_CASES=$ROOT/tools/config-compare/filter_cases.txt SS_FILTER_DUMP=$T/rust.jsonl cargo test --release -q -p silverstripe-assets --lib -- --ignored dump_filters 2>&1 | grep -E "panicked"
python3 -c "
import json
p=[json.loads(l) for l in open('$T/php.jsonl')]; r=[json.loads(l) for l in open('$T/rust.jsonl')]
bad=[(a,b) for a,b in zip(p,r) if a!=b] + ([('count',len(p),len(r))] if len(p)!=len(r) else [])
print('filters: OK', len(p)-len(bad), 'DIFF', len(bad))
for a,b in bad[:10]: print('  PHP ', a, '\n  RUST', b)
"
rm -rf $T
