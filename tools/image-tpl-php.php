<?php
// Reference rendering of a template from stdin with $Image = File::get()->byID(argv[1]) (Live, or Stage when argv[2]=Stage).
// Output: HTML followed by a final line "GRANTS: ..." with the session's AssetStore_Grants.
chdir(getenv('SS_PHP') ?: __DIR__ . '/../../ss-php');
require 'vendor/autoload.php';
use SilverStripe\Core\CoreKernel;
use SilverStripe\Control\HTTPApplication;
use SilverStripe\Control\HTTPRequest;
use SilverStripe\Control\Controller;
use SilverStripe\Assets\File;
use SilverStripe\TemplateEngine\SSTemplateEngine;
use SilverStripe\Model\ModelData;
use SilverStripe\Model\ArrayData;
use SilverStripe\View\ViewLayerData;
use SilverStripe\Versioned\Versioned;
use SilverStripe\Control\Session;
$in = stream_get_contents(STDIN);
$id = (int)($argv[1] ?? 0);
$stage = $argv[2] ?? 'Live';
$app = new HTTPApplication(new CoreKernel(BASE_PATH));
$app->execute(new HTTPRequest('GET', '/'), function (HTTPRequest $request) use ($in, $id, $stage) {
    Versioned::set_stage($stage === 'Stage' ? Versioned::DRAFT : Versioned::LIVE);
    $request->setSession(new Session([]));
    $c = Controller::create();
    $c->setRequest($request);
    $c->pushCurrent();
    $file = File::get()->byID($id);
    $data = ArrayData::create(['Image' => $file]);
    echo (new SSTemplateEngine())->renderString($in, ViewLayerData::create($data));
    echo "\nGRANTS: " . json_encode($request->getSession()->get('AssetStore_Grants'));
});
