<?php
// Merged config of all AdminController classes as PHP sees it (CMSMenu::get_cms_classes order),
// for comparing the Rust admin registry. Run with SS_DATABASE_NAME of the slot.
chdir(getenv('SS_PHP') ?: __DIR__ . '/../../ss-php');
require 'vendor/autoload.php';
use SilverStripe\Core\CoreKernel;
use SilverStripe\Control\HTTPApplication;
use SilverStripe\Control\HTTPRequest;
use SilverStripe\Core\ClassInfo;
use SilverStripe\Core\Config\Config;
use SilverStripe\Admin\AdminController;
use SilverStripe\Admin\CMSMenu;
use SilverStripe\Admin\LeftAndMain;
$app = new HTTPApplication(new CoreKernel(BASE_PATH));
$app->execute(new HTTPRequest('GET', '/'), function () {
    $out = ['subclasses' => array_values(ClassInfo::subclassesFor(AdminController::class))];
    foreach (['url' => CMSMenu::URL_PRIORITY, 'menu' => CMSMenu::MENU_PRIORITY] as $k => $s) {
        $out["order_$k"] = CMSMenu::get_cms_classes(AdminController::class, true, $s);
    }
    $out['menu_classes'] = CMSMenu::get_cms_classes();
    $out['default_panel'] = Config::inst()->get(SilverStripe\Admin\AdminRootController::class, 'default_panel');
    foreach (array_merge($out['order_url'], [LeftAndMain::class]) as $c) {
        $cfg = [];
        foreach (['url_segment', 'url_rule', 'url_priority', 'menu_priority', 'menu_title', 'menu_icon', 'menu_icon_class',
            'required_permission_codes', 'ignore_menuitem', 'section_name', 'model_class', 'tree_class',
            'extra_requirements_javascript', 'extra_requirements_css', 'extra_requirements_i18n', 'extra_requirements_themedCss',
            'allowed_actions', 'url_handlers', 'help_links', 'application_name'] as $p) {
            $cfg[$p] = Config::inst()->get($c, $p);
        }
        $cfg['ancestry'] = array_values(ClassInfo::ancestry($c));
        $cfg['extensions'] = Config::inst()->get($c, 'extensions');
        $out['classes'][$c] = $cfg;
    }
    echo json_encode($out, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES);
});
