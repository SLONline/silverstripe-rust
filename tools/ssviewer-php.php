<?php
// Reference SSViewer API: get_templates_by_class, themes, getBaseTag, rewrite_hash_links and
// MissingTemplateException – tools/ssviewer-compare.sh compares it with `ss-rust ssviewer-cases`.
chdir(getenv('SS_PHP') ?: __DIR__ . '/../../ss-php');
require 'vendor/autoload.php';
use SilverStripe\Control\HTTPApplication;
use SilverStripe\Control\HTTPRequest;
use SilverStripe\Control\HTTPResponse;
use SilverStripe\Core\CoreKernel;
use SilverStripe\View\SSViewer;
use SilverStripe\View\Dev\SSViewerTestState;

$app = new HTTPApplication(new CoreKernel(BASE_PATH));
$app->execute(new HTTPRequest('GET', '/'), function (HTTPRequest $request) {
    $classes = [
        ['Page', '', null],
        ['PageController', '', null],
        ['PageController', '_Layout', 'SilverStripe\CMS\Controllers\ContentController'],
        ['SilverStripe\Security\Security', '', 'SilverStripe\Control\Controller'],
        ['SilverStripe\Forms\Form', '_holder', 'SilverStripe\Forms\Form'],
        ['SilverStripe\Forms\TextField', '_holder', 'SilverStripe\Forms\FormField'],
        ['SilverStripe\CMS\Model\RedirectorPage', '', 'SilverStripe\CMS\Model\SiteTree'],
        ['SilverStripe\Admin\LeftAndMain', '_Content', null],
        ['Nonexistent\Klass', '', null],
    ];
    foreach ($classes as [$class, $suffix, $base]) {
        try {
            echo "get_templates_by_class($class, '$suffix', " . var_export($base, true) . "): "
                . json_encode(SSViewer::get_templates_by_class($class, $suffix, $base)) . "\n";
        } catch (Throwable $e) {
            echo "get_templates_by_class($class) EXCEPTION: " . $e->getMessage() . "\n";
        }
    }
    echo "get_themes: " . json_encode(SSViewer::get_themes()) . "\n";
    SSViewer::set_themes(['a', '$default']);
    echo "set_themes: " . json_encode(SSViewer::get_themes()) . "\n";
    SSViewer::add_themes(['b', 'a', 'c']);
    echo "add_themes: " . json_encode(SSViewer::get_themes()) . "\n";
    (new SSViewerTestState())->setUp(new class extends \SilverStripe\Dev\SapphireTest {
        public function __construct()
        {
        }
    });
    echo "after SSViewerTestState: " . json_encode(SSViewer::get_themes()) . "\n";
    echo "getRewriteHashLinksDefault: " . var_export(SSViewer::getRewriteHashLinksDefault(), true) . "\n";
    SSViewer::setRewriteHashLinksDefault('php');
    echo "setRewriteHashLinksDefault: " . var_export(SSViewer::getRewriteHashLinksDefault(), true) . "\n";
    SSViewer::setRewriteHashLinksDefault(null);
    echo "getBaseTag: " . SSViewer::getBaseTag() . "\n";
    echo "getBaseTag xhtml: " . SSViewer::getBaseTag(true) . "\n";
    foreach ([[], ['Nope'], ['Nope', ['type' => 'Includes', 'Nope2']]] as $t) {
        try {
            $html = SSViewer::create($t)->process(SilverStripe\Model\ArrayData::create(['Title' => 'T']));
            echo "process: " . strlen((string)$html) . " chars\n";
        } catch (Throwable $e) {
            echo "process EXCEPTION: " . $e->getMessage() . "\n";
        }
    }
    return new HTTPResponse('');
});
