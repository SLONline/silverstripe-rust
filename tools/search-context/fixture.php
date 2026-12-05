<?php
// SearchContext – reference for tools/search-context/compare.sh (Rust: `ss-rust search-context`).
// Case line: `<method>\t<sort: false|null|string>\t<limit: null|N|{"limit":N,"start":M}>\t<query string>[\t<existing class>]`.
// Context: new SearchContext(SiteTree, scaffoldSearchFields(), defaultSearchFilters()); output: count and IDs in order.
$CASES = file_get_contents($argv[1]);
ini_set('display_errors', 'stderr');
chdir(getenv('SS_PHP') ?: __DIR__ . '/../../../ss-php');
require 'vendor/autoload.php';
use SilverStripe\Core\CoreKernel;
use SilverStripe\Control\HTTPApplication;
use SilverStripe\Control\HTTPRequest;
use SilverStripe\CMS\Model\SiteTree;
use SilverStripe\ORM\Search\SearchContext;
use SilverStripe\Versioned\Versioned;
use SilverStripe\ORM\Search\BasicSearchContext;
use SilverStripe\Model\ArrayData;
use SilverStripe\Model\List\ArrayList;
use SilverStripe\Forms\FieldList;
use SilverStripe\Forms\TextField;

$app = new HTTPApplication(new CoreKernel(BASE_PATH));
$app->execute(new HTTPRequest('GET', '/'), function () use ($CASES) {
    Versioned::set_stage(Versioned::DRAFT);
    foreach (explode("\n", $CASES) as $line) {
        if (trim($line) === '' || $line[0] === '#') {
            continue;
        }
        echo "=== $line\n";
        $p = explode("\t", $line);
        [$method, $sort, $limit, $qs] = $p + [3 => ''];
        $sort = $sort === 'false' ? false : ($sort === 'null' ? null : $sort);
        $limit = $limit === 'null' ? null : (str_starts_with($limit, '{') ? json_decode($limit, true) : (int)$limit);
        parse_str($qs, $params);
        $st = SiteTree::singleton();
        $ctx = new SearchContext(SiteTree::class, $st->scaffoldSearchFields(), $st->defaultSearchFilters());
        try {
            if ($method === 'basic') {
                // BasicSearchContext over an ArrayList (ArrayData), fields Title, Note, Year
                $items = ArrayList::create();
                foreach ([[1, 'alpha', 2021, 12, null], [2, 'Beta', 2020, '7.5', ''], [3, 'gamma', 2022, 5, 'x'], [4, 'delta', 2020, 20, null],
                    [5, 'Epsilon', 2021, '7.5', 'y'], [6, 'zeta', 2022, 100, ''], [7, 'eta', 2020, 3, null], [8, 'theta', 2021, 11, 'z']] as [$id, $t, $y, $pr, $n]) {
                    $items->push(ArrayData::create(['ID' => $id, 'Title' => $t, 'Year' => $y, 'Price' => $pr, 'Note' => $n]));
                }
                $b = new BasicSearchContext(ArrayData::class, FieldList::create(TextField::create('Title'), TextField::create('Note'), TextField::create('Year')));
                $l = $b->getQuery($params, $sort, $limit, $items);
            } elseif ($method === 'getResults') {
                $l = $ctx->getResults($params, $sort, $limit);
            } else {
                $existing = isset($p[4]) ? $p[4]::get() : null;
                $l = $ctx->getQuery($params, $sort, $limit, $existing);
            }
            $ids = [];
            foreach ($l as $x) {
                $ids[] = $x->ID;
            }
            echo json_encode(['count' => $l->count(), 'ids' => $ids]) . "\n";
        } catch (Throwable $e) {
            echo json_encode(['EXCEPTION' => get_class($e) . ': ' . $e->getMessage()]) . "\n";
        }
    }
});
