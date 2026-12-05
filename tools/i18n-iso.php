<?php
// vendor/bin/sake tasks:i18nTextCollectorTask that writes lang/*.yml into ISO_I18N/<module>/lang
// instead of vendor/<module>/lang (i18nTextCollector::$baseSavePath). Existing translations
// (merge) are read from the project's modules. Assets go to ISO_ASSETS.
use SilverStripe\Cli\Sake;
use SilverStripe\Core\CoreKernel;
use SilverStripe\Core\Injector\Injector;
use SilverStripe\i18n\Messages\Reader;
use SilverStripe\i18n\Messages\Writer;
use SilverStripe\i18n\TextCollection\i18nTextCollector;
use SilverStripe\ORM\DB;

$save = getenv('ISO_I18N');
if (!$save) {
    fwrite(STDERR, "ISO_I18N not set\n");
    exit(2);
}
define('ASSETS_PATH', getenv('ISO_ASSETS') ?: sys_get_temp_dir() . '/i18n-iso-assets');
chdir(getenv('SS_PHP_ROOT') ?: dirname(__DIR__, 2) . '/ss-php');
$_SERVER['argv'][0] = getcwd() . '/vendor/bin/sake';
require_once getcwd() . '/vendor/silverstripe/framework/src/includes/autoload.php';
DB::setMustUsePrimary();
$kernel = new CoreKernel(BASE_PATH);
$kernel->boot(in_array('--flush', $_SERVER['argv']));

class IsoI18nTextCollector extends i18nTextCollector
{
    public function __construct($locale = null)
    {
        parent::__construct($locale);
        $this->baseSavePath = getenv('ISO_I18N');
    }
}

Injector::inst()->load([i18nTextCollector::class => [
    'class' => IsoI18nTextCollector::class,
    'properties' => ['Reader' => '%$' . Reader::class, 'Writer' => '%$' . Writer::class],
]]);
$sake = new Sake($kernel);
exit($sake->run());
