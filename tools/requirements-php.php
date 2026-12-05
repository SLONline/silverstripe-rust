<?php
// Reference Requirements / Requirements_Backend for the cases in tools/requirements-cases.json: each case is
// a new backend, a list of calls (ops) and the output of getJavascript/getCSS/getProvidedScripts, includeInResponse
// and includeInHTML. Combined files go to an in-memory GeneratedAssetHandler (the shared assets are not changed).
// tools/requirements-compare.sh compares it with `ss-rust requirements-cases`.
$CASES = file_get_contents($argv[1]);
chdir(getenv('SS_PHP') ?: __DIR__ . '/../../ss-php');
require 'vendor/autoload.php';
use SilverStripe\Assets\Storage\GeneratedAssetHandler;
use SilverStripe\Control\HTTPApplication;
use SilverStripe\Control\HTTPRequest;
use SilverStripe\Control\HTTPResponse;
use SilverStripe\Core\Config\Config;
use SilverStripe\Core\CoreKernel;
use SilverStripe\View\Requirements;
use SilverStripe\View\Requirements_Backend;
use SilverStripe\i18n\i18n;

class MemoryAssetHandler implements GeneratedAssetHandler
{
    public $files = [];
    public function getContentURL($filename, $callback = null)
    {
        if (!isset($this->files[$filename])) {
            if (!$callback) {
                return null;
            }
            $this->files[$filename] = call_user_func($callback);
        }
        return '/assets/' . $filename;
    }
    public function getContent($filename, $callback = null)
    {
        $this->getContentURL($filename, $callback);
        return $this->files[$filename] ?? null;
    }
    public function setContent($filename, $content)
    {
        $this->files[$filename] = $content;
    }
    public function removeContent($filename)
    {
        foreach (array_keys($this->files) as $f) {
            if ($f === $filename || strpos($f, $filename . '/') === 0) {
                unset($this->files[$f]);
            }
        }
    }
}

$cases = json_decode($CASES, true);
$app = new HTTPApplication(new CoreKernel(BASE_PATH));
$app->execute(new HTTPRequest('GET', '/'), function (HTTPRequest $request) use ($cases) {
    $defaultHtml = "<html><head><title>T</title></head><body><p>a</p><script>var x;</script></body></html>";
    foreach ($cases as $case) {
        Config::nest();
        foreach ($case['config'] ?? [] as $name => $value) {
            Config::modify()->set(Requirements_Backend::class, $name, $value);
        }
        $b = Requirements_Backend::create();
        $handler = new MemoryAssetHandler();
        $b->setAssetHandler($handler);
        Requirements::set_backend($b);
        echo "=== {$case['name']}\n";
        foreach ($case['ops'] as $op) {
            $m = array_shift($op);
            try {
                $r = null;
                switch ($m) {
                    case 'combineFiles':
                        $r = $b->combineFiles($op[0], $op[1], $op[2] ?? []);
                        break;
                    case 'add_i18n_javascript':
                        $r = $b->add_i18n_javascript($op[0], $op[1] ?? false);
                        break;
                    case 'javascriptTemplate':
                        $b->javascriptTemplate($op[0], $op[1], $op[2] ?? null);
                        break;
                    case 'setCombinedFilesFolder':
                        $b->setCombinedFilesFolder($op[0]);
                        break;
                    default:
                        $r = $b->$m(...$op);
                }
                if (is_array($r)) {
                    echo "$m: " . json_encode($r) . "\n";
                }
            } catch (Throwable $e) {
                echo "$m EXCEPTION: " . $e->getMessage() . "\n";
            }
        }
        echo "javascript: " . json_encode($b->getJavascript()) . "\n";
        echo "css: " . json_encode($b->getCSS()) . "\n";
        echo "provided: " . json_encode($b->getProvidedScripts()) . "\n";
        echo "customScript: " . json_encode($b->getCustomScripts()) . "\n";
        echo "customCSS: " . json_encode($b->getCustomCSS()) . "\n";
        echo "headTags: " . json_encode($b->getCustomHeadTags()) . "\n";
        echo "blocked: " . json_encode($b->getBlocked()) . "\n";
        echo "combined: " . json_encode($b->getCombinedFiles()) . "\n";
        try {
            $r = clone $b;
            $response = new HTTPResponse();
            $r->includeInResponse($response);
            echo "X-Include-JS: " . $response->getHeader('X-Include-JS') . "\n";
            echo "X-Include-CSS: " . $response->getHeader('X-Include-CSS') . "\n";
            echo "html:\n" . $b->includeInHTML($case['html'] ?? $defaultHtml) . "\n";
        } catch (Throwable $e) {
            echo "include EXCEPTION: " . $e->getMessage() . "\n";
        }
        ksort($handler->files);
        foreach ($handler->files as $f => $content) {
            echo "--- generated $f\n$content\n";
        }
        Config::unnest();
    }
    return new HTTPResponse('');
});
