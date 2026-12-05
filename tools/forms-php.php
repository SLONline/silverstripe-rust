<?php
// Reference rendering of form fields and forms (tools/forms-cases.json) – tools/forms-compare.sh compares the output
// with `ss-rust forms-cases`. Case: {"name", "field": spec | "form": {...}, "out": [...]}; field spec = {"_class", "args", "calls"}.
$CASES = file_get_contents($argv[1] ?? "php://stdin");
chdir(getenv('SS_PHP') ?: __DIR__ . '/../../ss-php');
require 'vendor/autoload.php';
use SilverStripe\Core\CoreKernel;
use SilverStripe\Control\HTTPApplication;
use SilverStripe\Control\HTTPRequest;
use SilverStripe\Control\Controller;
use SilverStripe\Control\Session;
use SilverStripe\Forms\Form;
use SilverStripe\Forms\FieldList;
use SilverStripe\Forms\Validation\RequiredFieldsValidator;
use SilverStripe\Forms\Schema\FormSchema;

$cases = json_decode($CASES, true);
$app = new HTTPApplication(new CoreKernel(BASE_PATH));
$app->execute(new HTTPRequest('GET', '/'), function (HTTPRequest $request) use ($cases) {
    $request->setSession(new Session([]));
    $c = Controller::create();
    $c->setRequest($request);
    $c->pushCurrent();
    foreach ($cases as $case) {
        echo "=== {$case['name']}\n";
        try {
            run_case($case);
        } catch (Throwable $e) {
            echo "EXCEPTION " . get_class($e) . ': ' . $e->getMessage() . "\n";
        }
    }
});

function build($v)
{
    if (is_array($v) && isset($v['_config'])) {
        $config = SilverStripe\Forms\HTMLEditor\HTMLEditorConfig::get($v['_config']);
        if (isset($v['rules'])) {
            $config->setElementRulesFromArray($v['rules']);
        }
        return $config;
    }
    if (is_array($v) && isset($v['_datalist'])) {
        return SilverStripe\ORM\DataList::create($v['_datalist']);
    }
    if (is_array($v) && isset($v['_class'])) {
        $class = 'SilverStripe\\Forms\\' . $v['_class'];
        $args = array_map('build', $v['args'] ?? []);
        $f = method_exists($class, 'create') ? $class::create(...$args) : new $class(...$args);
        foreach ($v['calls'] ?? [] as $call) {
            $m = array_shift($call);
            $f->$m(...array_map('build', $call));
        }
        return $f;
    }
    if (is_array($v) && isset($v['_list'])) {
        return FieldList::create(array_map('build', $v['_list']));
    }
    if (is_array($v)) {
        return array_map('build', $v);
    }
    return $v;
}

function out_field($f, $what)
{
    switch ($what) {
        case 'FieldHolder': return (string)$f->FieldHolder();
        case 'Field': return (string)$f->Field();
        case 'SmallFieldHolder': return (string)$f->SmallFieldHolder();
        case 'Schema': return json_encode($f->getSchemaData());
        case 'State': return json_encode($f->getSchemaState());
        case 'Validate': return json_encode($f->validate()->getMessages());
        case 'Value': return json_encode([$f->getValue(), $f->dataValue()]);
        case 'Requirements': return json_encode(array_keys(SilverStripe\View\Requirements::backend()->getJavascript()));
        case 'SaveInto':
            // a page: Content is HTMLText, Title Varchar, other names are no field of it
            $rec = SilverStripe\CMS\Model\SiteTree::create();
            try {
                $f->saveInto($rec);
            } catch (Exception $e) {
                return json_encode([$f->canSubmitValue(), 'EXCEPTION ' . $e->getMessage()]);
            }
            return json_encode([$f->canSubmitValue(), $rec->{$f->getName()}]);
        case 'EditorJS':
            $g = SilverStripe\Core\Injector\Injector::inst()->get(SilverStripe\TinyMCE\TinyMCEScriptGenerator::class);
            return $g->generateFilename($f->getEditorConfig()) . ' ' . sha1($g->generateContent($f->getEditorConfig()));
    }
    // RO… / Dis… = the same output of the readonly / disabled transformation (ROClass = its class)
    if (str_starts_with($what, 'RO')) {
        $t = $f->transform(new SilverStripe\Forms\ReadonlyTransformation());
        return $what === 'ROClass' ? get_class($t) : out_field($t, substr($what, 2));
    }
    if (str_starts_with($what, 'Print')) {
        $t = $f->transform(new SilverStripe\Forms\PrintableTransformation());
        return $what === 'PrintClass' ? get_class($t) : out_field($t, substr($what, 5));
    }
    if (str_starts_with($what, 'Dis')) {
        $t = $f->transform(new SilverStripe\Forms\DisabledTransformation());
        return $what === 'DisClass' ? get_class($t) : out_field($t, substr($what, 3));
    }
    return "?";
}

function run_case($case)
{
    if (isset($case['field'])) {
        $f = build($case['field']);
        foreach ($case['out'] as $o) {
            echo "--- $o\n" . out_field($f, $o) . "\n";
        }
        return;
    }
    $s = $case['form'];
    $form = Form::create(
        null,
        $s['name'] ?? 'Form',
        FieldList::create(array_map('build', $s['fields'] ?? [])),
        FieldList::create(array_map('build', $s['actions'] ?? [])),
        isset($s['required']) ? RequiredFieldsValidator::create($s['required']) : null
    );
    $form->setFormAction($s['action'] ?? '/test/Form');
    if (empty($s['token'])) {
        $form->disableSecurityToken();
    }
    foreach ($s['calls'] ?? [] as $call) {
        $m = array_shift($call);
        $form->$m(...array_map('build', $call));
    }
    if (isset($s['load'])) {
        $form->loadDataFrom($s['load']);
    }
    if (isset($s['submit'])) {
        $form->loadDataFrom($s['submit'], Form::MERGE_CLEAR_MISSING);
        $result = $form->validate();
        echo "--- Result\n" . json_encode([$result->isValid(), $result->getMessages()]) . "\n";
        echo "--- Data\n" . json_encode($form->getData()) . "\n";
    }
    foreach ($case['out'] as $o) {
        switch ($o) {
            case 'Form': $r = (string)$form->forTemplate(); break;
            case 'Schema': $r = json_encode(FormSchema::singleton()->getSchema($form)); break;
            case 'State': $r = json_encode(FormSchema::singleton()->getState($form)); break;
            default: $r = '?';
        }
        echo "--- $o\n$r\n";
    }
}
