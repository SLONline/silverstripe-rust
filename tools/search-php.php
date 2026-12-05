<?php
// SearchForm / ContentControllerSearchExtension / FulltextSearchable / MySQLDatabase::searchEngine() –
// reference for tools/search-compare.sh (Rust: `ss-rust search-cases`). FulltextSearchable::enable() is
// called here (the reference app does not enable it, and its config is not changed).
// `search-php.php build` – db:build without populate (SearchFields indexes); `search-php.php <cases>` – cases:
//   `results\t<Live|Stage>\t<Search>\t<start>\t<classes JSON|>`  getResults() (ID, class, Title, total)
//   `form\t<page ID>\t<Search>`                                 the page's SearchForm()->forTemplate()
//   `keywords\t<Search>`                                         processed keywords
$MODE = in_array($argv[1], ['build', 'http']) ? $argv[1] : realpath($argv[1]);
if (getenv('ISO_ASSETS')) {
    // db:build writes the static error pages: not into the project's assets
    define('ASSETS_PATH', getenv('ISO_ASSETS'));
}
chdir(getenv('SS_PHP') ?: __DIR__ . '/../../ss-php');
require 'vendor/autoload.php';
use SilverStripe\CMS\Controllers\ContentController;
use SilverStripe\CMS\Model\SiteTree;
use SilverStripe\CMS\Search\SearchForm;
use SilverStripe\Control\Controller;
use SilverStripe\Control\HTTPApplication;
use SilverStripe\Control\HTTPRequest;
use SilverStripe\Control\Session;
use SilverStripe\Core\CoreKernel;
use SilverStripe\Dev\Command\DbBuild;
use SilverStripe\ORM\Search\FulltextSearchable;
use SilverStripe\PolyExecution\PolyOutput;
use SilverStripe\Versioned\Versioned;

$app = new HTTPApplication(new CoreKernel(BASE_PATH));
if ($MODE === 'http') {
    // `search-php.php http <URL>`: the whole request (the site's middlewares, ContentController) with the
    // extension enabled by a middleware, after the kernel boot
    $url = $argv[2];
    [$path, $query] = array_pad(explode('?', $url, 2), 2, '');
    parse_str($query, $vars);
    $request = new HTTPRequest('GET', ltrim($path, '/'), $vars);
    $request->setIP('127.0.0.1');
    $request->addHeader('Host', '127.0.0.1');
    $request->setSession(new Session([]));
    $app->addMiddleware(new class implements SilverStripe\Control\Middleware\HTTPMiddleware {
        public function process(HTTPRequest $request, callable $delegate)
        {
            FulltextSearchable::enable();
            return $delegate($request);
        }
    });
    $response = $app->handle($request);
    echo $response->getStatusCode(), "\n", $response->getBody(), "\n";
    exit;
}
$app->execute(new HTTPRequest('GET', '/'), function () use ($MODE) {
    FulltextSearchable::enable();
    if ($MODE === 'build') {
        DbBuild::create()->doBuild(new PolyOutput(PolyOutput::FORMAT_ANSI), false);
        return;
    }
    foreach (explode("\n", file_get_contents($MODE)) as $line) {
        if (trim($line) === '' || $line[0] === '#') {
            continue;
        }
        echo "=== $line\n";
        $c = explode("\t", $line);
        try {
            if ($c[0] === 'keywords') {
                $form = new class extends SearchForm {
                    public function stars($k)
                    {
                        return $this->addStarsToKeywords($k);
                    }
                };
                echo json_encode($form->stars($c[1])), "\n";
            } elseif ($c[0] === 'results') {
                Versioned::set_stage($c[1]);
                $vars = ['Search' => $c[2]];
                if ($c[3] !== '') {
                    $vars['start'] = $c[3];
                }
                $request = new HTTPRequest('GET', 'x/SearchForm', $vars);
                $request->setSession(new Session([]));
                $controller = new Controller();
                $controller->setRequest($request);
                $form = SearchForm::create($controller, 'SearchForm');
                $form->getRequestHandler()->setRequest($request);
                if (($c[4] ?? '') !== '') {
                    $form->classesToSearch(json_decode($c[4], true));
                }
                $results = $form->getResults();
                $rows = [];
                foreach ($results as $r) {
                    $rows[] = [$r->ClassName, (int) $r->ID, $r->Title];
                }
                echo json_encode([$results->getTotalItems(), $results->getPageStart(), $results->getPageLength(), $rows]), "\n";
            } elseif ($c[0] === 'form') {
                Versioned::set_stage(Versioned::LIVE);
                $vars = $c[2] !== '' ? ['Search' => $c[2]] : [];
                $request = new HTTPRequest('GET', 'x', $vars);
                $request->setSession(new Session([]));
                $controller = ContentController::create(SiteTree::get()->byID($c[1]));
                $controller->setRequest($request);
                $controller->pushCurrent();
                echo $controller->SearchForm()->forTemplate(), "\n";
                $controller->popCurrent();
            }
        } catch (Throwable $e) {
            // DatabaseException: only the database's own message (the query text is formatted differently)
            $lines = explode("\n", trim($e->getMessage()));
            echo "EXCEPTION " . get_class($e) . ': ' . ($e instanceof SilverStripe\ORM\Connect\DatabaseException ? end($lines) : $e->getMessage()) . "\n";
        }
    }
});
