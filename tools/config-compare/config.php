<?php
// Dumps the full core config (private statics + YAML) of ss-php built with the unsorted module manifest
chdir(getenv('SS_PHP') ?: dirname(__DIR__, 3) . '/ss-php');
require 'vendor/autoload.php';
use SilverStripe\Core\CoreKernel;
use SilverStripe\Core\Config\CoreConfigFactory;
use SilverStripe\Core\Manifest\ModuleLoader;
use SilverStripe\Core\Manifest\ClassLoader;
$kernel = new CoreKernel(BASE_PATH);
$kernel->boot(false);
$mm = new SilverStripe\Core\Manifest\ModuleManifest(BASE_PATH);
$mm->init(false, true);
ModuleLoader::inst()->pushManifest($mm);
$factory = new CoreConfigFactory();
$c = $factory->createCore();
$names = array_values(ClassLoader::inst()->getManifest()->getClassNames());
$all = $c->getAll();
// a few merged lookups through the middlewares
$probe = [];
foreach ($names as $cl) { $probe[$cl] = [$c->get($cl, null), $c->get($cl, null, 1), $c->get($cl, null, 4)]; }
foreach ([] as $_x) {} 
foreach (['SilverStripe\\Security\\Member', 'SilverStripe\\CMS\\Model\\SiteTree', 'Page', 'SilverStripe\\Assets\\File', 'SilverStripe\\Assets\\Image', 'SilverStripe\\Security\\Group', 'SilverStripe\\SiteConfig\\SiteConfig', 'SilverStripe\\Admin\\LeftAndMain', 'SilverStripe\\CMS\\Controllers\\CMSMain'] as $cl) {
}
echo json_encode(['classes' => $names, 'config' => $all, 'probe' => $probe], JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE | JSON_PRESERVE_ZERO_FRACTION | JSON_PARTIAL_OUTPUT_ON_ERROR);
