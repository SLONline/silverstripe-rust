<?php
// Model\List (ArrayList, GroupedList, PaginatedList) in templates – reference for tools/list-compare.sh
// (Rust: `ss-rust list-cases`). Each line of tools/list-cases.txt = one template; the data is the same on both sides.
$CASES = file_get_contents($argv[1]);
chdir(getenv('SS_PHP') ?: __DIR__ . '/../../ss-php');
require 'vendor/autoload.php';
use SilverStripe\Control\HTTPApplication;
use SilverStripe\Control\HTTPRequest;
use SilverStripe\Core\CoreKernel;
use SilverStripe\Model\ArrayData;
use SilverStripe\Model\List\ArrayList;
use SilverStripe\Model\List\GroupedList;
use SilverStripe\Model\List\PaginatedList;
use SilverStripe\TemplateEngine\SSTemplateEngine;
use SilverStripe\View\ViewLayerData;

function items()
{
    $rows = [
        [1, 'alpha', 2021, 12, null], [2, 'Beta', 2020, '7.5', ''], [3, 'gamma', 2022, 5, 'x'], [4, 'delta', 2020, 20, null],
        [5, 'Epsilon', 2021, '7.5', 'y'], [6, 'zeta', 2022, 100, ''], [7, 'eta', 2020, 3, null], [8, 'theta', 2021, 11, 'z'],
    ];
    return array_map(fn($r) => ArrayData::create(['ID' => $r[0], 'Title' => $r[1], 'Year' => $r[2], 'Price' => $r[3], 'Note' => $r[4]]), $rows);
}

function paged($vars)
{
    $p = PaginatedList::create(ArrayList::create(items()), new HTTPRequest('GET', 'blog', $vars));
    $p->setPageLength(3);
    return $p;
}

$app = new HTTPApplication(new CoreKernel(BASE_PATH));
$app->execute(new HTTPRequest('GET', '/'), function () use ($CASES) {
    // fresh data per case: ViewLayerData caches method results on the shared objects
    $data = fn() => ArrayData::create([
        'Items' => ArrayList::create(items()),
        'Grouped' => GroupedList::create(ArrayList::create(items())),
        'Paged' => paged(['x' => 'a b', 'start' => '3']),
        'Paged0' => paged([]),
        'PagedLast' => paged(['start' => '6']),
    ]);
    foreach (explode("\n", $CASES) as $line) {
        if ($line === '') {
            continue;
        }
        echo "=== $line\n";
        try {
            echo (new SSTemplateEngine())->renderString($line, new ViewLayerData($data()), [], false), "\n";
        } catch (Throwable $e) {
            echo "EXCEPTION " . get_class($e) . ': ' . $e->getMessage() . "\n";
        }
    }
});
