<?php
// For crates/silverstripe/framework/src/orm/field_methods.rs: the database fields of every DataObject class that the class
// also has as a method (hasMethod($field) or hasMethod("get$field")) – a template finds them case-insensitively;
// other fields are found only by their exact name (ViewLayerData: isset($data->$name) → DataObject::hasField()).
// Output: line `Class<TAB>Field1,Field2…`.
chdir(getenv('SS_PHP') ?: __DIR__ . '/../../ss-php');
require 'vendor/autoload.php';
use SilverStripe\Control\HTTPApplication;
use SilverStripe\Control\HTTPRequest;
use SilverStripe\Core\ClassInfo;
use SilverStripe\Core\CoreKernel;
use SilverStripe\ORM\DataObject;

$app = new HTTPApplication(new CoreKernel(BASE_PATH));
$app->execute(new HTTPRequest('GET', '/'), function () {
    $classes = ClassInfo::subclassesFor(DataObject::class, false);
    sort($classes);
    foreach ($classes as $class) {
        if ((new ReflectionClass($class))->isAbstract()) {
            continue;
        }
        // without the constructor (Image queries the database in it); hasMethod() defines its methods itself (defineMethods())
        $obj = (new ReflectionClass($class))->newInstanceWithoutConstructor();
        $fields = [];
        foreach (array_keys(DataObject::getSchema()->fieldSpecs($class)) as $f) {
            if ($obj->hasMethod($f) || (strtolower($f) !== 'field' && $obj->hasMethod("get$f"))) {
                $fields[] = $f;
            }
        }
        echo $class, "\t", implode(',', $fields), "\n";
    }
    return new \SilverStripe\Control\HTTPResponse();
});
