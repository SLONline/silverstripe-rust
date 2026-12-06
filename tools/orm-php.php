<?php
// Interpreter of the ORM script (tools/orm-cases.txt) via the SS ORM – reference for tools/orm-compare.sh.
// Lines: `new <Class> [Field=value …]` (the result is $1, $2 …), `get <Class> <ID>`, `set $n Field=value …`,
// `write $n`, `delete $n`, Versioned: `stage Stage|Live`, `publish $n`, `publishRecursive $n`, `unpublish $n`, `archive $n`,
// `writeToStage $n Stage|Live`, `deleteFromStage $n Stage|Live`, `copyToStage $n Stage Live`,
// `rollback $n Version|Live` (rollbackRecursive, the result is the next $k), `getAtVersion $n Version|Stage|Live` (next $k),
// `versions $n` (get_all_versions), `show $n Field …` (prints the values), `member <ID>` (Security::setCurrentUser, 0 = nobody),
// ChangeSet: `addObject $cs $n`, `removeObject $cs $n`, `csPublish $cs`, `sync $cs`, `call $n method` (no arguments, var_export of the result). Values: without spaces or in "quotes"; null = NULL.
// Run only on ss_rust_orm_* DBs.
$db = getenv('SS_DATABASE_NAME');
if (!str_starts_with((string)$db, 'ss_rust_orm_')) { fwrite(STDERR, "only for ss_rust_orm_* (got $db)\n"); exit(1); }
chdir(getenv('SS_PHP') ?: __DIR__ . '/../../ss-php');
// ORM_ASSETS: an isolated copy of public/assets for this run (tools/orm-compare.sh), so file writes never touch the real store
if ($a = getenv('ORM_ASSETS')) { define('ASSETS_PATH', $a); }
require 'vendor/autoload.php';
use SilverStripe\Core\CoreKernel;
use SilverStripe\Control\HTTPApplication;
use SilverStripe\Control\HTTPRequest;
use SilverStripe\Core\ClassInfo;
use SilverStripe\ORM\DataObject;
use SilverStripe\ORM\DataList;
use SilverStripe\Versioned\Versioned;
use SilverStripe\Security\Member;
use SilverStripe\Security\Security;

function dump_value($r)
{
    if ($r instanceof \SilverStripe\ORM\DataObject) return get_class($r) . '#' . (int)$r->ID;
    if ($r instanceof \SilverStripe\Model\List\SS_List) return get_class($r) . '[' . implode(',', $r->column('ID')) . ']';
    if ($r instanceof \SilverStripe\ORM\FieldType\DBField) return get_class($r) . ':' . var_export($r->getValue(), true);
    if (is_array($r)) return json_encode($r, JSON_UNESCAPED_UNICODE|JSON_UNESCAPED_SLASHES);
    if (is_object($r)) return get_class($r);
    return var_export($r, true);
}

function eager_dump($o, array $parts): string
{
    $s = '#' . (int)$o->ID;
    if (!$parts) {
        return $s;
    }
    $rel = array_shift($parts);
    $v = $o->$rel();
    if ($v instanceof \SilverStripe\ORM\DataObject) {
        return "$s{{$rel}:" . eager_dump($v, $parts) . '}';
    }
    $items = [];
    foreach ($v as $item) {
        $items[] = eager_dump($item, $parts);
    }
    return "$s{{$rel}:" . ($v instanceof \SilverStripe\ORM\EagerLoadedList ? 'E' : 'L') . '[' . implode(',', $items) . ']}';
}

function args_of(string $s): array {
    preg_match_all('/(\S+?)=("(?:[^"\\\\]|\\\\.)*"|\S*)/u', $s, $m, PREG_SET_ORDER);
    $out = [];
    foreach ($m as $x) {
        $v = $x[2];
        if (strlen($v) >= 2 && $v[0] === '"') { $v = stripcslashes(substr($v, 1, -1)); }
        elseif ($v === 'null') { $v = null; }
        $out[$x[1]] = $v;
    }
    return $out;
}

// ORM_TEST_CLASSES=1: the fixture classes of ss-php/app/orm-test (TestOnly, in a _manifest_exclude directory,
// so the reference site never sees them) joined to the class manifest and the config of this run only
function register_orm_test_classes(): void
{
    $dir = BASE_PATH . '/app/orm-test';
    $manifest = \SilverStripe\Core\Manifest\ClassLoader::inst()->getManifest();
    $classes = [];
    foreach (glob("$dir/*.php") as $file) {
        require_once $file;
        $manifest->handleFile(basename($file), $file, true);
        $classes[] = 'App\\OrmTest\\' . basename($file, '.php');
    }
    // the descendants of each ancestor (ClassManifest::coalesceDescendants() runs only on a full regenerate)
    (function () use ($classes) {
        foreach ($classes as $class) {
            foreach (array_values(class_parents($class)) as $ancestor) {
                $this->descendants[strtolower($ancestor)][strtolower($class)] = $class;
            }
        }
    })->call($manifest);
    // the private statics as config (merged per name: a whole-class set would hide the inherited config)
    foreach ($classes as $class) {
        foreach ((new ReflectionClass($class))->getProperties(ReflectionProperty::IS_STATIC) as $prop) {
            if ($prop->isPrivate() && $prop->getDeclaringClass()->getName() === $class) {
                $v = $prop->getValue();
                is_array($v) ? \SilverStripe\Core\Config\Config::modify()->merge($class, $prop->getName(), $v) : \SilverStripe\Core\Config\Config::modify()->set($class, $prop->getName(), $v);
            }
        }
    }
    ClassInfo::flush();
    DataObject::getSchema()->reset();
}

$script = stream_get_contents(STDIN);
$app = new HTTPApplication(new CoreKernel(BASE_PATH));
$app->execute(new HTTPRequest('GET', '/'), function () use ($script) {
    if (getenv('ORM_TEST_CLASSES')) { register_orm_test_classes(); }
    $objs = [];
    foreach (preg_split('/\R/', trim($script)) as $line) {
        $line = trim($line);
        if ($line === '' || $line[0] === '#') { continue; }
        [$cmd, $rest] = array_pad(preg_split('/\s+/', $line, 2), 2, '');
        try {
            switch ($cmd) {
                case 'new':
                    [$cls, $a] = array_pad(preg_split('/\s+/', $rest, 2), 2, '');
                    $o = ClassInfo::class_name($cls) ? $cls::create() : null;
                    foreach (args_of($a) as $k => $v) { $o->$k = $v; }
                    $objs[] = $o; echo "\$" . count($objs) . " = new $cls\n"; break;
                case 'get':
                    [$cls, $id] = preg_split('/\s+/', $rest);
                    $objs[] = DataObject::get_by_id($cls, (int)$id); echo "\$" . count($objs) . " = get $cls $id\n"; break;
                case 'set':
                    [$n, $a] = array_pad(preg_split('/\s+/', $rest, 2), 2, '');
                    foreach (args_of($a) as $k => $v) { $objs[(int)substr($n, 1) - 1]->$k = $v; } break;
                case 'write':
                    $id = $objs[(int)substr($rest, 1) - 1]->write(); echo "write $rest -> $id\n"; break;
                case 'delete':
                    $objs[(int)substr($rest, 1) - 1]->delete(); echo "delete $rest\n"; break;
                case 'stage':
                    Versioned::set_stage($rest); echo "stage $rest\n"; break;
                case 'publish':
                    $r = $objs[(int)substr($rest, 1) - 1]->publishSingle(); echo "publish $rest -> " . var_export($r, true) . "\n"; break;
                case 'publishRecursive':
                    $r = $objs[(int)substr($rest, 1) - 1]->publishRecursive(); echo "publishRecursive $rest -> " . var_export($r, true) . "\n"; break;
                case 'unpublish':
                    $r = $objs[(int)substr($rest, 1) - 1]->doUnpublish(); echo "unpublish $rest -> " . var_export($r, true) . "\n"; break;
                case 'archive':
                    $r = $objs[(int)substr($rest, 1) - 1]->doArchive(); echo "archive $rest -> " . var_export($r, true) . "\n"; break;
                case 'writeToStage':
                case 'deleteFromStage':
                case 'copyToStage':
                    $p = preg_split('/\s+/', $rest); $o = $objs[(int)substr($p[0], 1) - 1];
                    if ($cmd === 'writeToStage') { $r = $o->writeToStage($p[1]); }
                    elseif ($cmd === 'deleteFromStage') { $r = $o->deleteFromStage($p[1]); }
                    else { $r = $o->copyVersionToStage($p[1], $p[2]); }
                    echo "$cmd $rest -> " . var_export($r, true) . "\n"; break;
                case 'rollback':
                case 'getAtVersion':
                    $p = preg_split('/\s+/', $rest); $o = $objs[(int)substr($p[0], 1) - 1];
                    $v = is_numeric($p[1]) ? (int)$p[1] : $p[1];
                    $r = $cmd === 'rollback' ? $o->rollbackRecursive($v) : $o->getAtVersion($v);
                    $objs[] = $r; echo "\$" . count($objs) . " = $cmd $rest -> " . ($r ? get_class($r) . '#' . $r->ID : 'NULL') . "\n"; break;
                case 'versions':
                    $o = $objs[(int)substr($rest, 1) - 1];
                    foreach (Versioned::get_all_versions(get_class($o), $o->ID) as $x) {
                        echo "  {$x->Version} " . (int)$x->WasPublished . (int)$x->WasDeleted . (int)$x->WasDraft . " " . $x->toMap()['ClassName'] . " " . $x->toMap()['Title'] . "\n";
                    } break;
                case 'show':
                    $p = preg_split('/\s+/', $rest); $o = $objs[(int)substr(array_shift($p), 1) - 1];
                    foreach ($p as $f) { echo "  $f = " . var_export($o->$f, true) . "\n"; } break;
                // siteconfig / errorpage: `requireDefaultRecords <Class>` (DB::alteration_message as in the CLI),
                // `currentSiteConfig` (the result is the next $k), `can $n|root <method> <MemberID|0>` (root =
                // SiteConfigPagePermissions), `call $n <method>` (scalar), `errorContent <code>` (length and sha1 of the static file),
                // `permissions <Class>` (providePermissions), `relate $n <many_many> ID…` (setByIDList)
                case 'relate':
                    $p = preg_split('/\s+/', $rest); $o = $objs[(int)substr(array_shift($p), 1) - 1]; $rel = array_shift($p);
                    $o->$rel()->setByIDList(array_map('intval', $p)); echo "relate $rest\n"; break;
                // has_many / many_many: `listAdd $n rel ID`, `listRemove $n rel ID`, `listRemoveAll $n rel`, `listIDs $n rel`
                case 'listAdd':
                case 'listRemove':
                case 'listRemoveAll':
                case 'listIDs':
                    $p = preg_split('/\s+/', $rest); $o = $objs[(int)substr($p[0], 1) - 1]; $rel = $p[1]; $l = $o->$rel();
                    if ($cmd === 'listAdd') { $l->add((int)$p[2]); }
                    elseif ($cmd === 'listRemove') { $l->removeByID((int)$p[2]); }
                    elseif ($cmd === 'listRemoveAll') { $l->removeAll(); }
                    else { echo "$cmd $rest -> " . implode(',', $l->sort('ID')->column('ID')) . "\n"; break; }
                    echo "$cmd $rest\n"; break;
                // ManyManyThroughList (LinkTracking, FileTracking): `through $n rel op …` with op ids, join (each item's
                // getJoin() record: class, ID, sorted toMap() without times; its source query params are not compared, as the
                // Rust CLI always has a reading mode where PHP's has none), info (getExtraFields,
                // getJoinTable, class, getForeignID), add ID [F=V…], addObj Class ID (then the item's getJoin()), remove ID,
                // removeObj Class ID, removeAll
                case 'through':
                    $p = preg_split('/\s+/', $rest); $o = $objs[(int)substr($p[0], 1) - 1]; $l = $o->{$p[1]}();
                    try {
                        switch ($p[2]) {
                            case 'ids': $r = implode(',', $l->sort('ID')->column('ID')); break;
                            case 'join':
                                $r = implode(' ', array_map(function ($i) {
                                    $j = $i->getJoin();
                                    if (!$j) { return $i->ID . ':none'; }
                                    $m = $j->toMap(); unset($m['LastEdited'], $m['Created']); ksort($m);
                                    return $i->ID . ':' . get_class($j) . '#' . (int)$j->ID . json_encode($m);
                                }, $l->sort('ID')->toArray()));
                                break;
                            case 'info': $r = json_encode([$l->getExtraFields(), $l->getJoinTable(), get_class($l), $l->getForeignID()]); break;
                            case 'add': $l->add((int)$p[3], args_of(implode(' ', array_slice($p, 4)))); $r = 'ok'; break;
                            case 'addObj':
                                $i = DataList::create($p[3])->byID((int)$p[4]); $l->add($i); $j = $i->getJoin();
                                $r = $j ? get_class($j) . '#' . (int)$j->ID : 'none'; break;
                            case 'remove': $l->removeByID((int)$p[3]); $r = 'ok'; break;
                            case 'removeObj': $l->remove(DataList::create($p[3])->byID((int)$p[4])); $r = 'ok'; break;
                            case 'removeAll': $l->removeAll(); $r = 'ok'; break;
                            default: $r = 'unknown op';
                        }
                    } catch (\Throwable $e) { $r = get_class($e) . ': ' . $e->getMessage(); }
                    echo "through $rest -> $r\n"; break;
                // DataList: `dlAggregate max|min|avg|sum Class Field [F=V]`, `dlExists Class [F=V]`,
                // `dlByList filter|exclude Class Other fieldTo fieldFrom [OtherF=V]`, `dlUnion Class F=V F=V [ALL|DISTINCT]`
                // `dlFilter filter|filterAny|exclude|excludeAny Class {"Field:Filter:mod": value, …}` -> sorted IDs
                // Hierarchy: `hier method Class ID [arg|arg]` on DataList::create(Class)->byID(ID); lists print IDs
                case 'hier':
                    $p = preg_split('/\s+/', $rest, 4); $o = DataList::create($p[1])->byID((int)$p[2]);
                    $args = isset($p[3]) ? array_map(fn ($a) => is_numeric($a) ? (int)$a : $a, explode('|', $p[3])) : [];
                    $v = $p[0] === 'canBeRoot' ? $o::config()->get('can_be_root') : $o->{$p[0]}(...$args);
                    if ($v instanceof \SilverStripe\Model\List\SS_List) { $v = $v->toArray(); }
                    if ($v instanceof DataObject) { $v = '#' . $v->ID; }
                    elseif (is_array($v)) { $v = implode(',', array_map(fn ($x) => $x instanceof DataObject ? $x->ID : $x, $v)); }
                    else { $v = var_export($v, true); }
                    echo "$cmd $rest -> $v\n"; break;
                // Extensible: `extensions Class` (get_extensions with arguments), `extHas Class Ext [strict]`,
                // `extAdd Class Ext`, `extRemove Class Ext`, `extSources Class` (get_extra_config_sources classes)
                case 'extensions':
                    echo "$cmd $rest -> " . implode(',', $rest::get_extensions(null, true)) . "\n"; break;
                case 'extHas':
                    $p = preg_split('/\s+/', $rest); echo "$cmd $rest -> " . var_export($p[0]::has_extension($p[1], null, (bool)($p[2] ?? false)), true) . "\n"; break;
                case 'extAdd':
                    $p = preg_split('/\s+/', $rest); echo "$cmd $rest -> " . var_export($p[0]::add_extension($p[1]), true) . "\n"; break;
                case 'extRemove':
                    $p = preg_split('/\s+/', $rest); $p[0]::remove_extension($p[1]); echo "$cmd $rest\n"; break;
                case 'extSources':
                    $s = $rest::get_extra_config_sources(); echo "$cmd $rest -> " . ($s === null ? 'NULL' : implode(',', array_filter($s, 'is_string'))) . "\n"; break;
                // `duplicate $n [Rel,Rel]` (duplicate(true, [..]) or the cascade_duplicates default) -> new $m and its ID;
                // `duplicateWithChildren Class ID` -> new $m and its ID
                case 'duplicate':
                    $p = preg_split('/\s+/', $rest); $o = $objs[(int)substr($p[0], 1) - 1];
                    $c = $o->duplicate(true, isset($p[1]) ? explode(',', $p[1]) : null); $objs[] = $c;
                    echo "\$" . count($objs) . " = $cmd $rest -> {$c->ID}\n"; break;
                case 'duplicateWithChildren':
                    $p = preg_split('/\s+/', $rest); $c = DataList::create($p[0])->byID((int)$p[1])->duplicateWithChildren(); $objs[] = $c;
                    echo "\$" . count($objs) . " = $cmd $rest -> {$c->ID}\n"; break;
                // `hierPrepopulate Class [ID,ID]` (Hierarchy::prepopulate_numchildren_cache), then `hier numChildren …` reads it;
                // `markedSet Class RootID threshold maxChildNodes [Field=V,V] [markById ID|markToExpose ID]` -> markedNodeIDs + marking classes
                case 'hierPrepopulate':
                    $p = preg_split('/\s+/', $rest);
                    \SilverStripe\ORM\Hierarchy\Hierarchy::prepopulate_numchildren_cache($p[0], isset($p[1]) ? array_map('intval', explode(',', $p[1])) : null);
                    echo "$cmd $rest -> " . var_export(\SilverStripe\ORM\Hierarchy\Hierarchy::numChildrenCacheIsPopulated($p[0]), true) . "\n"; break;
                case 'markedSet':
                    $p = preg_split('/\s+/', $rest); $root = DataList::create($p[0])->byID((int)$p[1]);
                    $set = \SilverStripe\ORM\Hierarchy\MarkedSet::create($root, 'AllChildren', 'numChildren', (int)$p[2], (int)$p[3]);
                    $i = 4;
                    if (isset($p[$i]) && str_contains($p[$i], '=')) {
                        [$f, $v] = explode('=', $p[$i], 2); $v = explode(',', $v);
                        $set->setMarkingFilter($f, count($v) > 1 ? $v : $v[0]); $i++;
                    }
                    $set->markPartialTree();
                    if (isset($p[$i])) {
                        $p[$i] === 'markToExpose' ? $set->markToExpose(DataList::create($p[0])->byID((int)$p[$i + 1])) : $set->markById((int)$p[$i + 1]);
                    }
                    $ids = $set->markedNodeIDs(); $mc = fn ($n) => $this->markingClasses($n);
                    $cls = array_map(fn ($id) => "$id:" . str_replace(' ', '.', $mc->call($set, DataList::create($p[0])->byID($id))), $ids);
                    echo "$cmd $rest -> " . implode(' ', $cls) . "\n"; break;
                // `dlList Class op op … terminal`: ops sort:F:DIR, reverse, limit:N:O, filter:F=V, exclude:F=V,
                // whereAny:pred|pred; terminal ids, first, last, count, column:F, columnUnique:F, canFilterBy:F, find:F:V
                // `dbQuery SQL`: DB::prepared_query(); a DatabaseException prints its class, message, SQL and
                // the DuplicateEntryException key/value
                // `requireTable Class`: DataObject::requireTable() of the class (fixture tables, ORM_TEST_CLASSES)
                case 'requireTable':
                    \SilverStripe\ORM\DB::get_schema()->schemaUpdate(fn () => DataObject::singleton($rest)->requireTable());
                    echo "$cmd $rest\n"; break;
                case 'membersByPermission':
                case 'groupsByPermission':
                    // `membersByPermission CODE[,CODE]` / `groupsByPermission CODE[,CODE]`: the record IDs
                    $codes = explode(',', trim($rest));
                    $list = $cmd === 'groupsByPermission' ? \SilverStripe\Security\Permission::get_groups_by_permission($codes) : \SilverStripe\Security\Permission::get_members_by_permission($codes);
                    $ids = []; foreach ($list as $r) { $ids[] = $r->ID; }
                    echo "$cmd $rest -> " . json_encode($ids) . "\n"; break;
                case 'permissionsForMember':
                case 'groupList':
                    // `permissionsForMember ID` / `groupList ID`: Permission::permissions_for_member() / groupList()
                    $res = $cmd === 'groupList' ? \SilverStripe\Security\Permission::groupList((int)$rest) : \SilverStripe\Security\Permission::permissions_for_member((int)$rest);
                    echo "$cmd $rest -> " . json_encode($res, JSON_UNESCAPED_UNICODE|JSON_UNESCAPED_SLASHES) . "\n"; break;
                case 'flushCache':
                    // `flushCache Class`: singleton(Class)->flushCache() (DataObject: all the caches)
                    DataObject::singleton($rest)->flushCache(); echo "$cmd $rest\n"; break;
                case 'dbQuery':
                    try { \SilverStripe\ORM\DB::prepared_query($rest, []); echo "$cmd $rest -> ok\n"; }
                    catch (\SilverStripe\ORM\Connect\DatabaseException $e) {
                        echo "$cmd $rest -> " . get_class($e) . ' ' . json_encode([$e->getMessage(), $e->getSQL(),
                            $e instanceof \SilverStripe\ORM\Connect\DuplicateEntryException ? [$e->getKeyName(), $e->getDuplicatedValue()] : null], JSON_UNESCAPED_UNICODE|JSON_UNESCAPED_SLASHES) . "\n";
                    } break;
                case 'dlList':
                    $p = preg_split('/\s+/', $rest); $l = DataList::create(array_shift($p)); $t = explode(':', array_pop($p));
                    foreach ($p as $op) {
                        $a = explode(':', $op, 3);
                        switch ($a[0]) {
                            case 'sort': $l = $l->sort($a[1], $a[2] ?? 'ASC'); break;
                            case 'reverse': $l = $l->reverse(); break;
                            case 'limit': $l = $l->limit($a[1] === 'null' ? null : (int)$a[1], (int)($a[2] ?? 0)); break;
                            case 'filter': $l = $l->filter(args_of($a[1])); break;
                            case 'exclude': $l = $l->exclude(args_of($a[1])); break;
                            case 'whereAny': $l = $l->whereAny(explode('|', $a[1])); break;
                            // `orderBy:"SiteTree"."Title"~DESC`: raw ORDER BY (~ a space)
                            case 'orderBy': $l = $l->orderBy(str_replace('~', ' ', $a[1] . (isset($a[2]) ? ':' . $a[2] : ''))); break;
                            // `with:name|Class|F1,F2[|recursive]`: DataQuery::with() of a DataList's query;
                            // `where:SQL` (~ a space)
                            case 'with':
                                $w = explode('|', $a[1]);
                                $l = $l->alterDataQuery(fn ($q) => $q->with($w[0], DataList::create($w[1])->dataQuery(), $w[2] === '' ? [] : explode(',', $w[2]), ($w[3] ?? '') === 'recursive'));
                                break;
                            case 'where': $l = $l->where(str_replace('~', ' ', $a[1] . (isset($a[2]) ? ':' . $a[2] : ''))); break;
                            // `removeFilterOn:EXPR` (~ a space), `selectFromTable:Table|F1,F2`: DataQuery methods
                            case 'removeFilterOn': $x = str_replace('~', ' ', $a[1] . (isset($a[2]) ? ':' . $a[2] : '')); $l = $l->alterDataQuery(fn ($q) => $q->removeFilterOn($x)); break;
                            // `selectField:EXPR|alias` (~ a space), `allowColliding`: setAllowCollidingFieldStatements(true)
                            case 'selectField': $w = explode('|', $a[1] . (isset($a[2]) ? ':' . $a[2] : '')); $l = $l->alterDataQuery(fn ($q) => $q->selectField(str_replace('~', ' ', $w[0]), ($w[1] ?? '') === '' ? null : $w[1])); break;
                            case 'useCache': $l = $l->setUseCache(true); break;
                            case 'allowColliding': $l = $l->alterDataQuery(fn ($q) => $q->setAllowCollidingFieldStatements(true)); break;
                            case 'selectFromTable': $w = explode('|', $a[1]); $l = $l->alterDataQuery(fn ($q) => $q->selectFromTable($w[0], explode(',', $w[1]))); break;
                            case 'eagerLoad': $l = $l->eagerLoad(...explode('|', $a[1])); break;
                            // `sortStr:Title~DESC,Parent.Title`: sort() with one string (~ a space, null = null)
                            case 'sortStr': $l = $l->sort($a[1] === 'null' ? null : str_replace('~', ' ', $a[1] . (isset($a[2]) ? ':' . $a[2] : ''))); break;
                            case 'orGroup':
                            case 'andGroup':
                                $l = $l->alterDataQuery(function ($q) use ($a) {
                                    $g = $a[0] === 'orGroup' ? $q->disjunctiveGroup() : $q->conjunctiveGroup();
                                    foreach (explode('|', $a[1]) as $w) { str_starts_with($w, 'any=') ? $g->whereAny(explode(',', substr($w, 4))) : $g->where($w); }
                                }); break;
                        }
                    }
                    $out = fn ($o) => $o ? '#' . $o->ID : 'NULL';
                    $v = match ($t[0]) {
                        'ids' => implode(',', $l->column('ID')),
                        // `firstRow` / `lastRow`: DataQuery::firstRow()/lastRow() executed, the raw row
                        // `sql`: the finalised SQL, whitespace collapsed
                        'sql' => implode(' ', preg_split('/\s+/', trim($l->dataQuery()->getFinalisedQuery()->sql($pp)))),
                        'firstRow' => ($r = $l->dataQuery()->firstRow()->execute()->record()) ? json_encode($r) : 'NULL',
                        'lastRow' => ($r = $l->dataQuery()->lastRow()->execute()->record()) ? json_encode($r) : 'NULL',
                        'first' => $out($l->first()),
                        'last' => $out($l->last()),
                        'count' => (string)$l->count(),
                        'column' => json_encode($l->column($t[1]), JSON_UNESCAPED_UNICODE|JSON_UNESCAPED_SLASHES),
                        'columnUnique' => json_encode($l->columnUnique($t[1]), JSON_UNESCAPED_UNICODE|JSON_UNESCAPED_SLASHES),
                        'canFilterBy' => var_export($l->canFilterBy($t[1]), true),
                        'find' => $out($l->find($t[1], $t[2])),
                        // `eager:A.B`: each record with the relations of the chain (E[…] an EagerLoadedList, L[…] another list)
                        'eager' => implode(' ', array_map(fn ($o) => eager_dump($o, explode('.', $t[1])), $l->toArray())),
                        // `chunked:N`: the IDs of chunkedFetch(N)
                        'chunked' => implode(',', array_map(fn ($o) => $o->ID, iterator_to_array($l->chunkedFetch((int)$t[1]), false))),
                    };
                    echo "$cmd $rest -> $v\n"; break;
                case 'dlFilter':
                    $p = preg_split('/\s+/', $rest, 3); $m = $p[0];
                    $ids = DataList::create($p[1])->$m(json_decode($p[2], true))->column('ID'); sort($ids);
                    echo "$cmd $rest -> " . implode(',', $ids) . "\n"; break;
                case 'dlAggregate':
                    $p = preg_split('/\s+/', $rest, 4); $l = DataList::create($p[1])->filter(args_of($p[3] ?? ''));
                    $fn = $p[0]; echo "$cmd $rest -> " . var_export((string) $l->$fn($p[2]), true) . "\n"; break;
                case 'dlExists':
                    $p = preg_split('/\s+/', $rest, 2); $l = DataList::create($p[0])->filter(args_of($p[1] ?? ''));
                    echo "$cmd $rest -> " . var_export($l->exists(), true) . "\n"; break;
                case 'dlByList':
                    $p = preg_split('/\s+/', $rest, 6); $other = DataList::create($p[2])->filter(args_of($p[5] ?? ''));
                    $l = DataList::create($p[1]);
                    $l = $p[0] === 'exclude' ? $l->excludeByList($other, $p[3], $p[4]) : $l->filterByList($other, $p[3], $p[4]);
                    $ids = $l->column('ID'); sort($ids); echo "$cmd $rest -> " . implode(',', $ids) . "\n"; break;
                case 'dlUnion':
                    $p = preg_split('/\s+/', $rest); $other = DataList::create($p[0])->filter(args_of($p[2]));
                    $l = DataList::create($p[0])->filter(args_of($p[1]))->alterDataQuery(fn ($q) => $q->union($other->dataQuery(), $p[3] ?? null));
                    $ids = array_map(fn ($o) => $o->ID, $l->toArray()); sort($ids); echo "$cmd $rest -> " . implode(',', $ids) . "\n"; break;
                case 'requireDefaultRecords':
                    singleton($rest)->requireDefaultRecords(); echo "requireDefaultRecords $rest\n"; break;
                case 'currentSiteConfig':
                    $o = \SilverStripe\SiteConfig\SiteConfig::current_site_config(); $objs[] = $o;
                    echo "\$" . count($objs) . " = currentSiteConfig -> " . $o->ID . "\n"; break;
                case 'can':
                    [$n, $m, $mid] = array_pad(preg_split('/\s+/', $rest), 3, '0');
                    $member = (int)$mid ? \SilverStripe\Security\Member::get()->byID((int)$mid) : null;
                    $o = $n === 'root' ? \SilverStripe\Core\Injector\Injector::inst()->get(\SilverStripe\SiteConfig\SiteConfigPagePermissions::class) : $objs[(int)substr($n, 1) - 1];
                    echo "can $rest -> " . var_export($o->$m($member), true) . "\n"; break;
                case 'errorContent':
                    $c = \SilverStripe\ErrorPage\ErrorPage::get_content_for_errorcode((int)$rest);
                    echo "errorContent $rest -> " . ($c === null ? 'NULL' : strlen($c) . ' ' . sha1($c)) . "\n"; break;
                case 'permissions':
                    foreach (singleton($rest)->providePermissions() as $code => $p) {
                        echo "  $code | {$p['name']} | {$p['category']} | {$p['help']} | {$p['sort']}\n";
                    } break;
                case 'member':
                    Security::setCurrentUser((int)$rest ? Member::get()->byID((int)$rest) : null); echo "member $rest\n"; break;
                case 'addObject':
                case 'removeObject':
                    $p = preg_split('/\s+/', $rest);
                    $objs[(int)substr($p[0], 1) - 1]->$cmd($objs[(int)substr($p[1], 1) - 1]); echo "$cmd $rest\n"; break;
                case 'csPublish':
                    $r = $objs[(int)substr($rest, 1) - 1]->publish(); echo "csPublish $rest -> " . var_export($r, true) . "\n"; break;
                case 'sync':
                    $objs[(int)substr($rest, 1) - 1]->sync(); echo "sync $rest\n"; break;
                // `dcall $n method arg…`: a DataObject method with arguments (~ a space, null = null); the result
                // dumped by dump_value()
                case 'dcall':
                    $p = preg_split('/\s+/', $rest); $m = $p[1];
                    $args = array_map(fn ($a) => preg_match('/^\$\d+$/', $a) ? $objs[(int)substr($a, 1) - 1] : ($a === 'null' ? null : ($a === 'true' ? true : ($a === 'false' ? false : str_replace('~', ' ', $a)))), array_slice($p, 2));
                    try {
                        $r = $objs[(int)substr($p[0], 1) - 1]->$m(...$args);
                        // newClassInstance(): the new record joins the objects
                        if ($m === 'newClassInstance') { $objs[] = $r; }
                        echo "dcall $rest -> " . dump_value($r) . "\n";
                    }
                    catch (\Throwable $e) { echo "dcall $rest -> " . get_class($e) . ': ' . $e->getMessage() . "\n"; }
                    break;
                // `dupdate $n F=V Rel.F=V`: update(); `getOne Class filter|- sort|-|null [nocache]`: DataObject::get_one();
                // `deleteById Class ID`: DataObject::delete_by_id()
                case 'dupdate':
                    [$n, $a] = array_pad(preg_split('/\s+/', $rest, 2), 2, '');
                    $o = $objs[(int)substr($n, 1) - 1]->update(args_of($a)); echo "dupdate $rest -> " . dump_value($o) . "\n"; break;
                case 'getOne':
                    $p = preg_split('/\s+/', $rest);
                    $f = ($p[1] ?? '-') === '-' ? '' : str_replace('~', ' ', $p[1]);
                    $so = ($p[2] ?? '-') === '-' ? '' : (($p[2] === 'null') ? null : str_replace('~', ' ', $p[2]));
                    try { $r = DataObject::get_one($p[0], $f, ($p[3] ?? '') !== 'nocache', $so); echo "getOne $rest -> " . dump_value($r) . "\n"; }
                    catch (\Throwable $e) { echo "getOne $rest -> " . get_class($e) . ': ' . $e->getMessage() . "\n"; }
                    break;
                case 'deleteById':
                    [$c, $i] = preg_split('/\s+/', $rest); DataObject::delete_by_id($c, (int)$i); echo "deleteById $rest\n"; break;
                case 'call':
                    $p = preg_split('/\s+/', $rest); $m = $p[1];
                    $r = $objs[(int)substr($p[0], 1) - 1]->$m(); echo "call $rest -> " . var_export($r, true) . "\n"; break;
                // htmleditor-tinymce: `generatedContent <path> <text>` (GeneratedAssetHandler::setContent),
                // `tinymceFlush` (TinyMCECombinedGenerator::flush), `tinymceFolder <folder>` (setFolderName ->
                // upload_folder_id), `i18nEntities <Class>` (provideI18nEntities)
                case 'generatedContent':
                    [$path, $text] = preg_split('/\s+/', $rest, 2);
                    \SilverStripe\Core\Injector\Injector::inst()->get(\SilverStripe\Assets\Storage\GeneratedAssetHandler::class)->setContent($path, $text);
                    echo "generatedContent $path\n"; break;
                case 'tinymceFlush':
                    \SilverStripe\TinyMCE\TinyMCECombinedGenerator::flush(); echo "tinymceFlush\n"; break;
                case 'tinymceFolder':
                    $c = \SilverStripe\TinyMCE\TinyMCEConfig::create()->setFolderName($rest);
                    echo "tinymceFolder $rest -> " . var_export($c->getOption('upload_folder_id'), true) . "\n"; break;
                case 'i18nEntities':
                    foreach (singleton($rest)->provideI18nEntities() as $k => $v) { echo "  $k | $v\n"; } break;
                // versioned: `versionList $n [field…]` (Versions(): Versioned_Version and relField of the fields)
                // `owners $n [nonrecursive]`: findOwners() as Class#ID
                // cms: `siteTreeFilter <CMSSiteTreeFilter_X|all>`
                case 'siteTreeFilter':
                    if ($rest === 'all') {
                        echo "siteTreeFilter all ->"; foreach (\SilverStripe\CMS\Controllers\CMSSiteTreeFilter::get_all_filters() as $c => $t) echo " $c=$t"; echo "\n"; break;
                    }
                    $cls = 'SilverStripe\\CMS\\Controllers\\' . $rest;
                    $l = (new $cls())->getFilteredPages(\SilverStripe\CMS\Model\SiteTree::get());
                    $rows = [];
                    foreach ($l as $x) $rows[$x->ID] = $x->ID . ':' . $x->Version . ':' . get_class($x) . ':' . $x->Title;
                    ksort($rows);
                    echo "siteTreeFilter $rest (" . $l->count() . ") ->"; foreach ($rows as $r) echo " $r"; echo "\n"; break;
                // cms: `siteTreeSearch <query string>`
                case 'siteTreeSearch':
                    parse_str($rest, $params);
                    try {
                        $l = \SilverStripe\CMS\Model\SiteTree::singleton()->getDefaultSearchContext()->getQuery($params);
                        $rows = [];
                        foreach ($l as $x) $rows[$x->ID] = $x->ID . ':' . $x->Version . ':' . $x->Title;
                        ksort($rows);
                        echo "siteTreeSearch $rest (" . $l->count() . ") ->"; foreach ($rows as $r) echo " $r"; echo "\n";
                    } catch (\InvalidArgumentException $e) { echo "siteTreeSearch $rest -> EXCEPTION " . $e->getMessage() . "\n"; }
                    break;
                case 'owners':
                    $p = preg_split('/\s+/', $rest); $o = $objs[(int)substr($p[0], 1) - 1];
                    $l = $o->findOwners(($p[1] ?? '') !== 'nonrecursive');
                    echo "owners $rest ->"; foreach ($l as $x) echo " " . get_class($x) . "#" . $x->ID; echo "\n"; break;
                case 'versionList':
                    $p = preg_split('/\s+/', $rest); $o = $objs[(int)substr(array_shift($p), 1) - 1];
                    foreach ($o->Versions() as $x) {
                        echo "  {$x->Version} " . $x->PublishedClass() . " " . var_export($x->Published(), true) . " "
                            . var_export($x->LiveVersion(), true) . " " . var_export($x->LatestDraftVersion(), true);
                        foreach ($p as $f) {
                            try { echo " | $f=" . var_export($x->relField($f), true); }
                            catch (\Throwable $e) { echo " | $f error " . $e->getMessage(); }
                        }
                        echo "\n";
                    } break;
                // `diff $a $b [ignore…]` (DataDifferencer: changedFieldNames, ChangedFields, diffedData),
                // `compareVersions $n from to` (diffedData: fields with an HTML diff, sorted)
                case 'diff':
                case 'compareVersions':
                    $p = preg_split('/\s+/', $rest); $o = $objs[(int)substr(array_shift($p), 1) - 1];
                    if ($cmd === 'diff') {
                        $b = $p[0] === 'null' ? null : $objs[(int)substr($p[0], 1) - 1]; array_shift($p);
                        $d = new \SilverStripe\Versioned\DataDifferencer($o, $b);
                        if ($p) { $d->ignoreFields($p); }
                        echo "  changed: " . implode(',', $d->changedFieldNames()) . "\n";
                        foreach ($d->ChangedFields() as $c) { echo "  field {$c->Name}: {$c->Diff}\n"; }
                        $diffed = $d->diffedData();
                    } else {
                        $diffed = $o->compareVersions((int)$p[0], (int)$p[1]);
                    }
                    $out = [];
                    // the fields diffedData() set (HTMLFragment saveInto(): changed fields of the clone)
                    foreach (array_keys($diffed->getChangedFields(false, DataObject::CHANGE_STRICT)) as $k) { $out[$k] = $diffed->getField($k); }
                    ksort($out);
                    foreach ($out as $k => $v) { echo "  diffed $k: $v\n"; }
                    break;
                default:
                    echo "? $line\n";
            }
        } catch (\Throwable $e) {
            echo "error " . get_class($e) . ": " . $e->getMessage() . "\n";
        }
    }
});
