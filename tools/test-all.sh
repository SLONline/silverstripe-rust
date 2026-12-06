#!/bin/zsh
# All comparisons with PHP for this checkout/worktree (ports and DB from tools/env.sh).
source ${0:A:h}/env.sh
cd $ROOT
fail=0
cargo test --release -q 2>&1 | grep -E "test result|FAILED|panicked" | grep -v " 0 passed; 0 failed" || true
PHP=$PHP_URL RS=$RS_URL ./compare.sh $(cat urls-test.txt) | tail -1 || fail=1
tools/session-compare.sh $(cat urls-test.txt) | tail -1
tools/sc-compare.sh parse 2>/dev/null | tail -1
PHP=$PHP_URL RS=$RS_URL ./compare.sh $(cat tools/urls-assets.txt) | tail -1
tools/image-compare.sh | tail -1
tools/assets-flow.sh | tail -1
tools/security-flow.sh | tail -1
tools/forms-compare.sh | tail -1
tools/admin-compare.sh | tail -1
tools/cms-compare.sh | tail -1
tools/dcf-compare.sh | tail -1
tools/list-compare.sh | tail -1
tools/template-compare.sh | tail -1
tools/template-compare.sh tools/template-cases-orm.txt | tail -1
tools/template-compare.sh tools/template-cases-model.txt | tail -1
tools/dbfield-orm-compare.sh | tail -1
tools/filters-compare.sh | tail -1
tools/scaffolder-compare.sh | tail -1
tools/scaffolder-compare.sh tools/default-form-cases.txt | tail -1
tools/html5-compare.sh | tail -1
tools/htmlpurifier-compare.sh | tail -1
tools/htmlpurifier-compare.sh tools/htmlpurifier-cases-upstream.txt | tail -1
tools/htmlpurifier-libxml-compare.sh | tail -1
tools/fixture-compare.sh | tail -2
tools/relation-validation-compare.sh | tail -1
tools/embed-compare.sh | tail -1
tools/requirements-compare.sh | tail -1
tools/ssviewer-compare.sh | tail -1
tools/search-compare.sh | tail -1
tools/connect-compare.sh | tail -1
tools/schema-compare.sh | tail -1
tools/cms-add-flow.sh | tail -1
echo "tools/login-flow.sh must be run separately (PHP rate limit: 10 logins per minute)"
tools/orm-compare.sh | tail -1
tools/orm-compare.sh tools/orm-cases-small.txt | tail -1
tools/orm-compare.sh tools/orm-cases-versioned.txt | tail -1
tools/orm-compare.sh tools/orm-cases-cms.txt | tail -1
tools/orm-compare.sh tools/orm-cases-relations.txt | tail -1
tools/orm-compare.sh tools/orm-cases-naming.txt | tail -1
ORM_TEST_CLASSES=1 tools/orm-compare.sh tools/orm-cases-through.txt | tail -1
tools/mime-compare.sh | tail -1
tools/useragent-compare.sh | tail -1
tools/egulias-extra-compare.sh 5000 | tail -1
tools/igbinary-compare.sh 3000 1 | tail -1
tools/redis-compare.sh | tail -1
tools/memcached-compare.sh | tail -1
