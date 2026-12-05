<?php
// ORM\Filters (SearchFilter::apply()/exclude() over DataQuery) – reference for tools/filters-compare.sh
// (Rust: `ss-rust filters-cases`). Line: `<class>\t<Field[:Filter[:modifiers]]>\t<JSON value>\t<apply|exclude>`;
// output: the last WHERE predicate and its parameters; for a filter over a relation (`Rel.Field`, `Rel.Count()`) also joins,
// HAVING, GROUP BY and the IDs the query finds (stage Draft).
$CASES = file_get_contents($argv[1]);
chdir(getenv('SS_PHP') ?: __DIR__ . '/../../ss-php');
require 'vendor/autoload.php';
use SilverStripe\Control\HTTPApplication;
use SilverStripe\Control\HTTPRequest;
use SilverStripe\Core\CoreKernel;
use SilverStripe\Core\Injector\Injector;
use SilverStripe\ORM\DataList;
use SilverStripe\Versioned\Versioned;

$app = new HTTPApplication(new CoreKernel(BASE_PATH));
$app->execute(new HTTPRequest('GET', '/'), function () use ($CASES) {
    Versioned::set_stage(Versioned::DRAFT);
    foreach (explode("\n", $CASES) as $line) {
        if (trim($line) === '' || $line[0] === '#') {
            continue;
        }
        [$class, $spec, $json, $mode] = explode("\t", $line);
        echo "=== $line\n";
        try {
            $parts = explode(':', $spec);
            $field = array_shift($parts);
            $filterName = array_shift($parts) ?: 'ExactMatch';
            $filter = Injector::inst()->create("DataListFilter.$filterName", $field, json_decode($json, true), $parts);
            $query = DataList::create($class)->dataQuery();
            $beforeWhere = $query->query()->getWhere();
            $fromBefore = array_keys($query->query()->getFrom());
            $filter->setModel($class);
            $mode === 'exclude' ? $filter->exclude($query) : $filter->apply($query);
            // the predicates the filter added (a subclass list's ClassName filter may come later in the array)
            $beforeWhere = array_map('serialize', $beforeWhere);
            $where = array_values(array_filter($query->query()->getWhere(), fn ($w) => !in_array(serialize($w), $beforeWhere, true)));
            $out = [];
            foreach ($where as $w) {
                foreach ($w as $predicate => $params) {
                    $out[] = [$predicate, array_values((array) $params)];
                }
            }
            echo json_encode([$out, $filter->isEmpty()]), "\n";
            if (strpos($field, '.') !== false) {
                foreach ($query->query()->getFrom() as $alias => $join) {
                    if (in_array($alias, $fromBefore, true) || !is_array($join)) {
                        continue;
                    }
                    echo "JOIN {$join['type']} {$join['table']} AS $alias ON " . implode(' AND ', (array) $join['filter']), "\n";
                }
                foreach ($query->query()->getHaving() as $h) {
                    foreach ($h as $predicate => $params) {
                        echo 'HAVING ', json_encode([$predicate, array_values((array) $params)]), "\n";
                    }
                }
                foreach ($query->query()->getGroupBy() as $g) {
                    echo "GROUPBY $g\n";
                }
                try {
                    $ids = array_map('intval', $query->column('ID'));
                    sort($ids);
                    echo 'IDS ', implode(',', $ids), "\n";
                } catch (Throwable $e) {
                    echo 'QUERY ERROR ', get_class($e), "\n";
                }
            }
        } catch (Throwable $e) {
            echo "EXCEPTION " . get_class($e) . ': ' . $e->getMessage() . "\n";
        }
    }
});
