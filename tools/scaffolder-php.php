<?php
// DataObject::scaffoldFormFields() (FormScaffolder) – reference for tools/scaffolder-compare.sh (Rust: `ss-rust scaffolder-cases`).
// Case line: `<class>\t<record ID, 0 = singleton>\t<JSON params>`; output: fields in FieldList::recursiveWalk() order,
// one per line: class, name, title, getAttributes() and, for selection fields, the source.
$CASES = file_get_contents($argv[1]);
chdir(getenv('SS_PHP') ?: __DIR__ . '/../../ss-php');
require 'vendor/autoload.php';
use SilverStripe\Core\CoreKernel;
use SilverStripe\Control\HTTPApplication;
use SilverStripe\Control\HTTPRequest;
use SilverStripe\ORM\DataObject;
use SilverStripe\Forms\SelectField;
use SilverStripe\Forms\SearchableDropdownField;

// a current controller for Form (Controller::curr())
function formController()
{
    static $c = null;
    if (!$c) {
        $req = new HTTPRequest('GET', '/');
        $req->setSession(new SilverStripe\Control\Session(['SecurityID' => 'harnesstoken']));
        $c = new SilverStripe\Control\Controller();
        $c->setRequest($req);
        $c->pushCurrent();
    }
    return $c;
}

$app = new HTTPApplication(new CoreKernel(BASE_PATH));
$app->execute(new HTTPRequest('GET', '/'), function () use ($CASES) {
    foreach (explode("\n", $CASES) as $line) {
        if (trim($line) === '') {
            continue;
        }
        [$class, $id, $json] = explode("\t", $line, 3);
        echo "=== $line\n";
        try {
            $params = json_decode($json, true);
            // a form loads a new record (create(), with its defaults); scaffolding uses the singleton
            $obj = $id ? DataObject::get_by_id($class, (int)$id) : (!empty($params['__form']) ? $class::create() : singleton($class));
            // {"__form": true}: DefaultFormFactory::getForm() with the record, its fields
            // {"__readonly": true}: the form made readonly (Form::makeReadonly())
            if (!empty($params['__form'])) {
                $form = (new SilverStripe\Forms\DefaultFormFactory())->getForm(formController(), 'Form', ['Record' => $obj]);
                if (!empty($params['__readonly'])) {
                    $form->makeReadonly();
                }
                $fields = $form->Fields();
            } else {
                $fields = $obj->scaffoldFormFields($params);
            }
            $fields->recursiveWalk(function ($f) {
                $row = [get_class($f), $f->getName(), $f->Title()];
                if ($f instanceof SilverStripe\Forms\GridField\GridField) {
                    // GridField: its config, list and columns (getAttributes() needs a form)
                    $columns = $f->getConfig()->getComponentByType(SilverStripe\Forms\GridField\GridFieldDataColumns::class);
                    $row[] = array_map('get_class', $f->getConfig()->getComponents()->toArray());
                    $row[] = [$f->getModelClass(), $f->getList()->count(), $columns ? $columns->getDisplayFields($f) : null];
                } elseif (!$f->isComposite()) {
                    $row[] = $f->getAttributes();
                    if ($f instanceof SearchableDropdownField) {
                        $row[] = [$f->getIsLazyLoaded(), $f->getLazyLoadLimit(), $f->getLabelField()];
                    } elseif ($f instanceof SelectField) {
                        $row[] = $f->getSource();
                    }
                }
                echo json_encode($row) . "\n";
            });
        } catch (Throwable $e) {
            echo "EXCEPTION " . get_class($e) . ': ' . $e->getMessage() . "\n";
        }
    }
});
