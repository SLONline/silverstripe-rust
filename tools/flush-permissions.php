<?php
// Flushes the PHP persistent permission cache (InheritedPermissionFlusher::flush() – InheritedPermissions
// SiteTree/File and CMSMain) without ?flush=1, which needs confirmation in live mode. The cache is not tied
// to the DB, so it must be flushed after permissions are changed directly in the DB (SiteConfig, groups).
chdir(getenv('SS_PHP') ?: __DIR__ . '/../../ss-php');
require 'vendor/autoload.php';
use SilverStripe\Core\CoreKernel;
use SilverStripe\Control\HTTPApplication;
use SilverStripe\Control\HTTPRequest;
use SilverStripe\Security\InheritedPermissionFlusher;
$app = new HTTPApplication(new CoreKernel(BASE_PATH));
$app->execute(new HTTPRequest('GET', '/'), function () {
    InheritedPermissionFlusher::flush();
    // CMSMain::getCreatableSubClasses() (data-allowedchildren)
    \SilverStripe\Core\Injector\Injector::inst()->get(\Psr\SimpleCache\CacheInterface::class . '.SiteTree_CreatableChildren')->clear();
});
