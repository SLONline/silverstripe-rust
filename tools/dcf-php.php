<?php
// DependentCompositeField (silverstripe/admin) – reference output; tools/dcf-compare.sh compares it with `ss-rust dcf-cases`.
// Nothing uses the field in plain SS6, so the cases build the field and form directly (themes as in LeftAndMain).
chdir(getenv('SS_PHP') ?: __DIR__ . '/../../ss-php');
require 'vendor/autoload.php';
use SilverStripe\Admin\Forms\DependentCompositeField;
use SilverStripe\Control\Controller;
use SilverStripe\Control\HTTPApplication;
use SilverStripe\Control\HTTPRequest;
use SilverStripe\Control\Session;
use SilverStripe\Core\CoreKernel;
use SilverStripe\Core\Injector\Injector;
use SilverStripe\Forms\CompositeField;
use SilverStripe\Forms\ConfirmedPasswordField;
use SilverStripe\Forms\DropdownField;
use SilverStripe\Forms\FieldList;
use SilverStripe\Forms\Form;
use SilverStripe\Forms\Schema\FormSchema;
use SilverStripe\Forms\TextField;
use SilverStripe\View\SSViewer;

const SOURCES = ['de' => ['be' => 'Berlin', 'mu' => 'Munich'], 'fr' => ['paris' => 'Paris', 'lyon' => 'Lyon']];
const UPDATE_URL = 'admin/test/EditForm/field/Dep/getUpdatedChildrenSchema';

function children()
{
    return [
        TextField::create('Country', 'Country', 'de'),
        DropdownField::create('City', 'City', SOURCES['de'], 'be'),
        TextField::create('Note', 'Note'),
    ];
}

function city_callback()
{
    return function ($deps, $orig) {
        return DropdownField::create('City', 'City', SOURCES[$deps['Country']->dataValue()] ?? []);
    };
}

function callbacks()
{
    return [
        'City' => ['fields' => ['Country'], 'callback' => city_callback()],
        'Note' => ['fields' => ['Country', 'City'], 'callback' => function ($deps, $orig) {
            $orig->setDescription('Country ' . json_encode($deps['Country']->dataValue()) . ', city ' . json_encode($deps['City']->dataValue()));
            return null;
        }],
    ];
}

function dcf($callbacks = null)
{
    return DependentCompositeField::create('Dep', 'dcftest', children(), $callbacks ?? callbacks());
}

function form($field)
{
    $form = Form::create(null, 'EditForm', FieldList::create($field, TextField::create('Other')), FieldList::create());
    $form->setFormAction('admin/test/EditForm');
    $form->disableSecurityToken();
    return $form;
}

function out($label, $s)
{
    echo "--- $label\n$s\n";
}

function post($vars, $session, $url = UPDATE_URL)
{
    $req = new HTTPRequest('POST', $url, [], $vars);
    $req->setSession($session);
    return $req;
}

function response($r)
{
    out('Response', $r->getStatusCode() . ' ' . $r->getHeader('Content-Type') . ' ' . $r->getBody());
}

/** a field and form built while the application's current request is $url (with $session) */
function with_current_request($url, $session, $fn)
{
    $req = new HTTPRequest('GET', $url);
    $req->setSession($session);
    Injector::inst()->registerService($req, HTTPRequest::class);
    try {
        $fn();
    } finally {
        Injector::inst()->unregisterNamedObject(HTTPRequest::class);
    }
}

function updated_session()
{
    $session = new Session([]);
    $f = dcf();
    form($f);
    $f->setRequest($req = post(['origValues' => ['Country' => 'de', 'City' => 'be', 'Note' => ''], 'fieldName' => 'Country', 'newValue' => 'fr'], $session));
    $f->getUpdatedChildrenSchema($req);
    return $session;
}

$CASES = [
    'err-empty' => fn() => DependentCompositeField::create('Dep', 'p', []),
    'err-composite' => fn() => DependentCompositeField::create('Dep', 'p', [CompositeField::create(TextField::create('X'))]),
    'err-confirmed' => fn() => DependentCompositeField::create('Dep', 'p', [ConfirmedPasswordField::create('Pw')]),
    'err-duplicate' => fn() => DependentCompositeField::create('Dep', 'p', [TextField::create('A'), TextField::create('A')]),
    'err-no-dependant' => fn() => dcf(['Missing' => ['fields' => ['Country'], 'callback' => city_callback()]]),
    'err-empty-dependant' => fn() => dcf(['' => ['fields' => ['Country'], 'callback' => city_callback()]]),
    'err-self' => fn() => dcf(['City' => ['fields' => ['City'], 'callback' => city_callback()]]),
    'err-no-dependency' => fn() => dcf(['City' => ['fields' => ['Nope'], 'callback' => city_callback()]]),
    'err-order' => fn() => dcf(['Country' => ['fields' => ['City'], 'callback' => city_callback()]]),
    'err-no-fields' => fn() => dcf(['City' => ['fields' => [], 'callback' => city_callback()]]),
    'noform-holder' => function () {
        out('FieldHolder', dcf()->FieldHolder());
    },
    'form-render' => function () {
        $f = dcf();
        $form = form($f);
        out('FieldHolder', $f->FieldHolder());
        out('Schema', json_encode($f->getSchemaData()));
        out('State', json_encode($f->getSchemaState()));
        out('FormSchema', json_encode(FormSchema::singleton()->getSchema($form)));
        out('FormState', json_encode(FormSchema::singleton()->getState($form)));
    },
    'form-tag-legend' => function () {
        $f = dcf();
        $f->setTag('fieldset')->setLegend('Location');
        form($f);
        out('Schema', json_encode($f->getSchemaData()));
    },
    'form-data' => function () {
        $f = dcf();
        $form = form($f);
        $form->loadDataFrom(['Country' => 'fr', 'City' => 'lyon', 'Note' => 'n', 'Other' => 'o']);
        out('Data', json_encode($form->getData()));
        out('FormState', json_encode(FormSchema::singleton()->getState($form)));
        out('Validate', json_encode($f->validate()->getMessages()));
    },
    'form-invalid' => function () {
        $f = dcf();
        $form = form($f);
        $form->loadDataFrom(['City' => 'zz']);
        out('Validate', json_encode($f->validate()->getMessages()));
    },
    'readonly' => function () {
        $f = dcf();
        form($f);
        $ro = $f->performReadonlyTransformation();
        out('Schema', json_encode($ro->getSchemaData()));
        out('Original', json_encode($f->getSchemaData()));
    },
    'disabled' => function () {
        $f = dcf();
        form($f);
        $dis = $f->performDisabledTransformation();
        out('Schema', json_encode($dis->getSchemaData()));
    },
    'update' => function () {
        $session = new Session([]);
        $f = dcf();
        form($f);
        $f->setRequest($req = post(['origValues' => ['Country' => 'de', 'City' => 'be', 'Note' => ''], 'fieldName' => 'Country', 'newValue' => 'fr'], $session));
        response($f->getUpdatedChildrenSchema($req));
        out('Session', json_encode($session->getAll()));
        out('Schema', json_encode($f->getSchemaData()));
    },
    'update-city' => function () {
        $session = new Session([]);
        $f = dcf();
        form($f);
        $f->setRequest($req = post(['origValues' => ['Country' => 'de', 'City' => 'be', 'Note' => 'x'], 'fieldName' => 'City', 'newValue' => 'mu'], $session));
        response($f->getUpdatedChildrenSchema($req));
    },
    'update-errors' => function () {
        $session = new Session([]);
        $f = dcf();
        form($f);
        foreach ([
            [],
            ['origValues' => ['a', 'b'], 'fieldName' => 'Country'],
            ['origValues' => 'x', 'fieldName' => 'Country'],
            ['origValues' => ['Country' => 'de']],
            ['origValues' => ['Country' => 'de'], 'fieldName' => 'Nope'],
            ['origValues' => ['Country' => 'de'], 'fieldName' => ['Country']],
            ['origValues' => ['Country' => 'de'], 'fieldName' => '0'],
        ] as $vars) {
            $f->setRequest($req = post($vars, $session));
            response($f->getUpdatedChildrenSchema($req));
        }
        out('Session', json_encode($session->getAll()));
    },
    'after-update-field-url' => function () {
        $session = updated_session();
        with_current_request('admin/test/EditForm/field/Dep/field/City', $session, function () {
            $f = dcf();
            form($f);
            out('Schema', json_encode($f->getSchemaData()));
        });
    },
    'after-update-other-url' => function () {
        $session = updated_session();
        with_current_request('admin/test/schema/x', $session, function () {
            $f = dcf();
            form($f);
            out('Schema', json_encode($f->getSchemaData()));
        });
    },
    'callback-bad-name' => function () {
        $f = dcf(['City' => ['fields' => ['Country'], 'callback' => fn($d, $o) => TextField::create('Town')]]);
        form($f);
        out('Schema', json_encode($f->getSchemaData()));
    },
    'callback-composite' => function () {
        $f = dcf(['City' => ['fields' => ['Country'], 'callback' => fn($d, $o) => CompositeField::create(TextField::create('City'))]]);
        form($f);
        out('Schema', json_encode($f->getSchemaData()));
    },
    'callback-same-field' => function () {
        $f = dcf(['City' => ['fields' => ['Country'], 'callback' => fn($d, $o) => $o->setTitle('Mesto ' . $d['Country']->dataValue())]]);
        form($f);
        out('Schema', json_encode($f->getSchemaData()));
    },
];

$app = new HTTPApplication(new CoreKernel(BASE_PATH));
$app->execute(new HTTPRequest('GET', '/'), function (HTTPRequest $request) use ($CASES) {
    // LeftAndMain.admin_themes
    SSViewer::set_themes(['silverstripe/admin:cms-forms', '$default']);
    $request->setSession(new Session([]));
    $c = Controller::create();
    $c->setRequest($request);
    $c->pushCurrent();
    foreach ($CASES as $name => $fn) {
        echo "=== $name\n";
        try {
            $fn();
        } catch (Throwable $e) {
            echo "EXCEPTION " . get_class($e) . ': ' . $e->getMessage() . "\n";
        }
    }
});
