<?php
// Dumps getServiceName / getServiceSpec / has for a list of service names, on a fresh injector
chdir(getenv('SS_PHP') ?: dirname(__DIR__, 3) . '/ss-php');
require 'vendor/autoload.php';
use SilverStripe\Core\CoreKernel;
use SilverStripe\Core\Config\Config;
use SilverStripe\Core\Injector\Injector;
use SilverStripe\Core\Manifest\ClassLoader;
$kernel = new CoreKernel(BASE_PATH);
$kernel->boot(false);
$names = array_keys(Config::inst()->get(Injector::class));
$names = array_merge($names, array_values(ClassLoader::inst()->getManifest()->getClassNames()));
$names = array_merge($names, ['Psr\\Log\\LoggerInterface.errorhandler', 'Psr\\SimpleCache\\CacheInterface.cacheblock', 'Psr\\SimpleCache\\CacheInterface.nothing.deeper', 'NoSuchService', 'NoSuch.dotted', '.leading', 'Injector']);
$names = array_values(array_unique($names));
file_put_contents($argv[1], implode("\n", $names));
$inj = new Injector(['locator' => SilverStripe\Core\Injector\SilverStripeServiceConfigurationLocator::class]);
$out = [];
foreach ($names as $n) {
  $out[$n] = [$inj->getServiceName($n), $inj->getServiceSpec($n), $inj->has($n)];
}
echo json_encode($out, JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE | JSON_PRESERVE_ZERO_FRACTION | JSON_PARTIAL_OUTPUT_ON_ERROR);
