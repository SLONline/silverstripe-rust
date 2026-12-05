<?php
// i18nTextCollector diagnostics (read-only, writes nothing): modules in order and, for every file,
// the result of collectFromORM / collectFromCode / collectFromEntityProviders / collectFromTemplate as JSON.
// Usage: SS_PHP_ROOT=… php tools/i18n-dump.php > out/i18n/ref.json
use SilverStripe\Core\CoreKernel;
use SilverStripe\i18n\TextCollection\i18nTextCollector;
use SilverStripe\ORM\DB;

define('ASSETS_PATH', getenv('ISO_ASSETS') ?: sys_get_temp_dir() . '/i18n-iso-assets');
chdir(getenv('SS_PHP_ROOT') ?: dirname(__DIR__, 2) . '/ss-php');
require_once getcwd() . '/vendor/silverstripe/framework/src/includes/autoload.php';
DB::setMustUsePrimary();
$kernel = new CoreKernel(BASE_PATH);
$kernel->boot(false);

$c = i18nTextCollector::create();
$call = function ($name, ...$args) use ($c) {
    $m = new ReflectionMethod($c, $name);
    return $m->invokeArgs($c, $args);
};
$out = ['modules' => [], 'files' => []];
foreach ($call('getModulesAndThemes') as $key => $module) {
    $out['modules'][] = ['key' => $key, 'name' => $module->getName(), 'path' => $module->getRelativePath()];
    foreach ($call('getFileListForModule', $module) as $file) {
        $rel = substr($file, strlen(BASE_PATH) + 1);
        $content = file_get_contents($file);
        $entry = ['module' => $key];
        if (pathinfo($file, PATHINFO_EXTENSION) === 'php') {
            $entry['orm'] = $c->collectFromORM($file);
            $entry['code'] = $c->collectFromCode($content, $file, $module);
            $entry['providers'] = $c->collectFromEntityProviders($file, $module);
        } else {
            $entry['template'] = $c->collectFromTemplate($content, $file, $module);
        }
        $out['files'][$rel] = $entry;
    }
}
$out['byModule'] = $call('getEntitiesByModule');
$out['resolved'] = $call('resolveDuplicateConflicts', $out['byModule']);
echo json_encode($out, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE);
