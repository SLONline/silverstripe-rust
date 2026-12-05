<?php
// Reference [embed] shortcode (EmbedShortcodeProvider) and EmbedContainer for the cases in tools/embed-cases.json:
// the case's Embed\Extractor has the url, title, image and code detectors from the case (no network) – compared by
// tools/embed-compare.sh with `ss-rust embed-cases`.
$CASES = file_get_contents($argv[1]);
chdir(getenv('SS_PHP') ?: __DIR__ . '/../../ss-php');
require 'vendor/autoload.php';
use SilverStripe\Core\CoreKernel;
use SilverStripe\Control\HTTPApplication;
use SilverStripe\Control\HTTPRequest;
use SilverStripe\Core\Injector\Injector;
use SilverStripe\View\Embed\EmbedContainer;
use SilverStripe\View\Embed\Embeddable;
use SilverStripe\View\Shortcodes\EmbedShortcodeProvider;
use SilverStripe\View\Parsers\ShortcodeParser;
use Embed\Detectors\Detector;
use Embed\EmbedCode;
use Embed\Extractor;
use GuzzleHttp\Psr7\Uri;
use GuzzleHttp\Psr7\Request;
use GuzzleHttp\Psr7\Response;
use Psr\SimpleCache\CacheInterface;
use Symfony\Component\Cache\Adapter\ArrayAdapter;
use Symfony\Component\Cache\Psr16Cache;

class FixedDetector extends Detector
{
    public $value;
    public function detect()
    {
        return $this->value;
    }
}

class CaseEmbedContainer extends EmbedContainer
{
    public function __construct(string $url)
    {
        parent::__construct($url);
        $this->embed = new Embed\Embed();
    }

    public static $case;
    private $caseExtractor;
    public function getExtractor(): Extractor
    {
        $case = static::$case;
        if (isset($case['error'])) {
            throw new Embed\Http\NetworkException($case['error'], 0, new Request('GET', 'https://e.com'));
        }
        if (!isset($case['extractor'])) {
            // a case without an extractor reads the URL (the embed/embed library, over the network)
            return parent::getExtractor();
        }
        if (!$this->caseExtractor) {
            $e = $case['extractor'];
            $uri = new Uri($e['url']);
            $x = new Extractor($uri, new Request('GET', $uri), new Response(200, [], ''), new Embed\Http\Crawler());
            $set = function ($name, $value) use ($x) {
                $d = new FixedDetector($x);
                $d->value = $value;
                $x->addDetector($name, $d);
            };
            $set('url', $uri);
            $set('title', $e['title'] ?? null);
            $set('image', isset($e['image']) ? new Uri($e['image']) : null);
            $set('code', array_key_exists('html', $e) ? new EmbedCode($e['html'], $e['width'] ?? null, $e['height'] ?? null) : null);
            $this->caseExtractor = $x;
        }
        return $this->caseExtractor;
    }
}

$cases = json_decode($CASES, true);
$app = new HTTPApplication(new CoreKernel(BASE_PATH));
$app->execute(new HTTPRequest('GET', '/'), function (HTTPRequest $request) use ($cases) {
    Injector::inst()->registerService(new Psr16Cache(new ArrayAdapter()), CacheInterface::class . '.EmbedShortcodeProvider');
    Injector::inst()->load([Embeddable::class => ['class' => CaseEmbedContainer::class]]);
    foreach ($cases as $case) {
        echo "=== {$case['name']}\n";
        CaseEmbedContainer::$case = $case;
        $args = [];
        foreach ($case['args'] as [$k, $v]) {
            $args[$k] = $v;
        }
        try {
            echo "shortcode: " . EmbedShortcodeProvider::handle_shortcode($args, $case['content'] ?? '', ShortcodeParser::get('default'), 'embed') . "\n";
            // the second call reads the cache
            echo "cached: " . EmbedShortcodeProvider::handle_shortcode($args, $case['content'] ?? '', ShortcodeParser::get('default'), 'embed') . "\n";
            $c = Injector::inst()->create(Embeddable::class, $case['container_url'] ?? 'https://e.com');
            echo "validate: " . var_export($c->validate(), true) . "\n";
            echo "type: " . $c->getType() . "\n";
            echo "width: " . $c->getWidth() . ", height: " . $c->getHeight() . "\n";
            echo "name: " . $c->getName() . "\n";
            echo "preview: " . $c->getPreviewURL() . "\n";
        } catch (Throwable $e) {
            echo "EXCEPTION " . get_class($e) . ': ' . $e->getMessage() . "\n";
        }
    }
});
