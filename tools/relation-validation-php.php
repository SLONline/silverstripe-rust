<?php
chdir($argv[1]); require "vendor/autoload.php";
use SilverStripe\Core\CoreKernel; use SilverStripe\Core\ClassInfo; use SilverStripe\ORM\DataObject; use SilverStripe\Dev\Validation\RelationValidationService;
$k = new CoreKernel(getcwd()); $k->boot();
$s = RelationValidationService::singleton();
echo "== validateRelations\n"; foreach ($s->validateRelations() as $m) echo "$m\n";
echo "== inspectClasses\n"; foreach ($s->inspectClasses(array_values(ClassInfo::subclassesFor(DataObject::class))) as $m) echo "$m\n";
echo "== inspectClasses non-DataObject\n"; foreach ($s->inspectClasses(['SilverStripe\Control\Controller']) as $m) echo "$m\n";
