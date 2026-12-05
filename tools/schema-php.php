<?php
// DataObjectSchema and EagerLoadedList through SS (the reference of tools/schema-compare.sh; Rust: `ss-rust schema-cases`).
// Each line of tools/schema-cases.txt is a command; the output is `> line` followed by the result (JSON or text).
// Reads the database only (SS_DATABASE_NAME, usually ss_rust_test).
chdir(getenv('SS_PHP') ?: __DIR__ . '/../../ss-php');
require 'vendor/autoload.php';
use SilverStripe\Core\CoreKernel;
use SilverStripe\Control\HTTPApplication;
use SilverStripe\Control\HTTPRequest;
use SilverStripe\Core\Injector\Injector;
use SilverStripe\ORM\DataObject;
use SilverStripe\ORM\DataList;
use SilverStripe\ORM\DataObjectSchema;
use SilverStripe\ORM\EagerLoadedList;
use SilverStripe\Model\List\SS_List;

function j($v): string {
    return json_encode($v);
}

function arg($v) {
    if ($v === 'null') { return null; }
    if ($v === 'true') { return true; }
    if ($v === 'false') { return false; }
    if (preg_match('/^-?\d+$/', $v)) { return (int)$v; }
    if (str_starts_with($v, '[') || str_starts_with($v, '{')) { return json_decode($v, true); }
    return $v;
}

// Field=value&… (a value with commas is a list)
function filters_of(string $s): array {
    $out = [];
    foreach (explode('&', $s) as $kv) {
        if ($kv === '') { continue; }
        [$k, $v] = explode('=', $kv, 2);
        $out[$k] = str_contains($v, ',') ? array_map('arg', explode(',', $v)) : arg($v);
    }
    return $out;
}

function eager_data(DataObject $o): array {
    $p = new ReflectionProperty(DataObject::class, 'eagerLoadedData');
    return $p->getValue($o);
}

function describe($v): string {
    if ($v instanceof EagerLoadedList) {
        return 'EagerLoadedList<' . $v->dataClass() . '>[' . implode(',', array_map(fn ($o) => $o->ID, $v->toArray())) . ']';
    }
    if ($v instanceof DataObject) {
        return $v->ClassName . '#' . (int)$v->ID;
    }
    return var_export($v, true);
}

// prints the eager loaded data of a record for the rest of the chain
function dump_chain(DataObject $o, array $chain, string $indent): void {
    $rel = array_shift($chain);
    $data = eager_data($o);
    if (!array_key_exists($rel, $data)) { echo "$indent$rel: (not loaded)\n"; return; }
    $v = $data[$rel];
    echo "$indent$rel: " . describe($v) . "\n";
    if (!$chain) { return; }
    $items = $v instanceof EagerLoadedList ? $v->toArray() : [$v];
    foreach ($items as $item) {
        echo "$indent  " . describe($item) . "\n";
        dump_chain($item, $chain, "$indent    ");
    }
}

function eager_list(string $class, string $chains, string $where) {
    $l = DataList::create($class)->sort('ID');
    if ($where !== '' && $where !== '-') { $l = $l->filter(filters_of($where)); }
    return $l->eagerLoad(...explode(',', $chains));
}

$script = stream_get_contents(STDIN);
$app = new HTTPApplication(new CoreKernel(BASE_PATH));
$app->execute(new HTTPRequest('GET', '/'), function () use ($script) {
    $s = DataObject::getSchema();
    foreach (preg_split('/\R/', trim($script)) as $line) {
        $line = trim($line);
        if ($line === '' || $line[0] === '#') { continue; }
        echo "> $line\n";
        $a = preg_split('/\s+/', $line);
        $cmd = array_shift($a);
        try {
            switch ($cmd) {
                // DataObjectSchema
                case 'tableName': case 'baseDataClass': case 'baseDataTable': case 'classHasTable': case 'tableClass':
                    echo j($s->$cmd($a[0])) . "\n"; break;
                case 'fieldSpecs':
                    echo j($s->fieldSpecs($a[0], (int)($a[1] ?? 0))) . "\n"; break;
                case 'fieldSpec':
                    echo j($s->fieldSpec($a[0], $a[1], (int)($a[2] ?? 0))) . "\n"; break;
                case 'databaseFields': case 'compositeFields':
                    echo j($s->$cmd($a[0], ($a[1] ?? '1') === '1')) . "\n"; break;
                case 'databaseIndexes':
                    // the keys of an index spec in one order (buildCustomDatabaseIndexes() adds 'type' after 'columns' for a list)
                    echo j(array_map(fn ($i) => is_array($i) ? ['type' => $i['type'], 'columns' => $i['columns']] + $i : $i, $s->databaseIndexes($a[0], ($a[1] ?? '1') === '1'))) . "\n"; break;
                case 'databaseField': case 'compositeField':
                    echo j($s->$cmd($a[0], $a[1], ($a[2] ?? '1') === '1')) . "\n"; break;
                case 'tableForField': case 'classForField': case 'manyManyComponent': case 'manyManyExtraFieldsForComponent':
                case 'hasOneComponent': case 'hasOneComponentHandlesMultipleRelations': case 'unaryComponent': case 'getHasManyComponentDetails':
                    echo j($s->$cmd($a[0], $a[1])) . "\n"; break;
                case 'sqlColumnForField':
                    echo j($s->sqlColumnForField($a[0], $a[1], $a[2] ?? null)) . "\n"; break;
                case 'hasManyComponent': case 'belongsToComponent':
                    echo j($s->$cmd($a[0], $a[1], ($a[2] ?? '1') === '1')) . "\n"; break;
                case 'getRemoteJoinField':
                    $poly = false;
                    $r = $s->getRemoteJoinField($a[0], $a[1], $a[2] ?? 'has_many', $poly);
                    echo j([$r, $poly]) . "\n"; break;
                case 'deriveIndexFromSort':
                    $sort = implode(' ', array_slice($a, 2, -1));
                    echo j($s->deriveIndexFromSort($a[0], json_decode($a[1], true), json_decode($sort, true) ?? $sort, end($a))) . "\n"; break;
                // DataList::eagerLoad(): eager <Class> <chains,…> [Field=value&…|-]
                case 'eager':
                    foreach (eager_list($a[0], $a[1], $a[2] ?? '') as $o) {
                        echo describe($o) . "\n";
                        foreach (explode(',', $a[1]) as $chain) { dump_chain($o, explode('.', $chain), '  '); }
                    }
                    break;
                // operations on an EagerLoadedList: elist <Class> <ID> <relation> [op …] <result>
                case 'elist':
                    $o = eager_list($a[0], $a[2], 'ID=' . $a[1])->first();
                    $rel = explode('.', $a[2])[0];
                    $v = eager_data($o)[$rel] ?? null;
                    if (!$v instanceof EagerLoadedList) { echo 'not an EagerLoadedList: ' . describe($v) . "\n"; break; }
                    $ops = array_slice($a, 3);
                    $t = explode(':', array_pop($ops), 3);
                    foreach ($ops as $op) {
                        $x = explode(':', $op, 3);
                        $rest = substr($op, strlen($x[0]) + 1);
                        if ($x[0] === 'sort') { $x = array_map(fn ($y) => str_replace('~', ' ', trim($y, '"')), $x); }
                        $v = match ($x[0]) {
                            'filter', 'filterAny', 'exclude', 'excludeAny', 'addFilter' => $v->{$x[0]}(filters_of($rest)),
                            'filter2', 'exclude2' => $v->{substr($x[0], 0, -1)}(...array_map('arg', explode('=', $rest, 2))),
                            'sort' => isset($x[2]) ? $v->sort($x[1], $x[2]) : $v->sort(arg($x[1])),
                            'sortArr' => $v->sort(json_decode($rest, true)),
                            'reverse' => $v->reverse(),
                            'limit' => $v->limit(arg($x[1]), (int)($x[2] ?? 0)),
                            'byIDs' => $v->byIDs(array_map('intval', explode(',', $x[1]))),
                            'filterByList' => $v->filterByList(DataList::create($x[1])->filter(filters_of($x[2] ?? '')), 'ID', 'ID'),
                            'excludeByList' => $v->excludeByList(DataList::create($x[1])->filter(filters_of($x[2] ?? '')), 'ID', 'ID'),
                            'subtract' => $v->subtract(DataList::create($x[1])->filter(filters_of($x[2] ?? ''))),
                        };
                    }
                    $r = match ($t[0]) {
                        'ids' => implode(',', array_map(fn ($o) => $o->ID, $v->toArray())),
                        'count' => $v->count(),
                        'exists' => $v->exists(),
                        'first' => describe($v->first()),
                        'last' => describe($v->last()),
                        'byID' => describe($v->byID((int)$t[1])),
                        'find' => describe($v->find($t[1], arg($t[2]))),
                        'hasID' => $v->hasID((int)$t[1]),
                        'column' => $v->column($t[1]),
                        'columnUnique' => $v->columnUnique($t[1]),
                        'map' => $v->map($t[1], $t[2] ?? 'Title')->toArray(),
                        'max', 'min', 'avg', 'sum' => $v->{$t[0]}($t[1]),
                        'canFilterBy' => $v->canFilterBy($t[1]),
                        'canSortBy' => $v->canSortBy($t[1]),
                        'extraFields' => $v->getExtraFields(),
                        'extraData' => $v->getExtraData($rel, (int)$t[1]),
                        'relation' => ($r = $v->relation($t[1])) instanceof EagerLoadedList ? describe($r) : '(DB query)',
                        'offsetExists' => isset($v[(int)$t[1]]),
                        'offsetGet' => describe($v[(int)$t[1]]),
                        'nestedRows' => array_map(fn ($r) => $r['ID'], $v->toNestedArray()),
                    };
                    echo (is_string($r) ? $r : j($r)) . "\n"; break;
                default:
                    echo "unknown command\n";
            }
        } catch (\Throwable $e) {
            echo 'error ' . get_class($e) . ': ' . $e->getMessage() . "\n";
        }
    }
});
