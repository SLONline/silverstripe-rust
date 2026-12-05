<?php
// ORM\Connect via SS (DB, MySQLDatabase, MySQLiConnector, MySQLQuery/MySQLStatement, MySQLSchemaManager) –
// reference for tools/connect-compare.sh. Lines `command arguments`, arguments separated by ` | `.
// Prepared/inline parameters: i:5, f:1.5, b:1, n: (NULL), s:text, no prefix = text.
// Run only against ss_rust_orm_* databases.
$db = getenv('SS_DATABASE_NAME');
if (!str_starts_with((string)$db, 'ss_rust_orm_')) { fwrite(STDERR, "only for ss_rust_orm_* (got $db)\n"); exit(1); }
chdir(getenv('SS_PHP') ?: __DIR__ . '/../../ss-php');
require 'vendor/autoload.php';
use SilverStripe\Core\CoreKernel;
use SilverStripe\Control\HTTPApplication;
use SilverStripe\Control\HTTPRequest;
use SilverStripe\ORM\DB;

function param(string $s) {
    if (preg_match('/^([ifbns]):(.*)$/s', $s, $m)) {
        switch ($m[1]) {
            case 'i': return (int)$m[2];
            case 'f': return (float)$m[2];
            case 'b': return (bool)$m[2];
            case 'n': return null;
            case 's': return $m[2];
        }
    }
    return $s;
}
function ex($v): string { return var_export($v, true); }
function rows($q): void {
    if (!$q) { echo "  (null)\n"; return; }
    echo "  numRecords: " . ex($q->numRecords()) . "\n";
    foreach ($q as $i => $row) {
        $out = [];
        foreach ($row as $k => $v) { $out[] = "$k=" . ex($v); }
        echo "  $i: " . implode(', ', $out) . "\n";
    }
}
function spec_list(array $l): string {
    $out = [];
    foreach ($l as $k => $v) { $out[] = "$k=" . (is_array($v) ? json_encode($v) : $v); }
    return implode('; ', $out);
}

$script = stream_get_contents(STDIN);
$app = new HTTPApplication(new CoreKernel(BASE_PATH));
$app->execute(new HTTPRequest('GET', '/'), function () use ($script) {
    $conn = DB::get_conn();
    $schema = DB::get_schema();
    foreach (preg_split('/\R/', trim($script)) as $line) {
        if (trim($line) === '' || $line[0] === '#') { continue; }
        [$cmd, $rest] = array_pad(preg_split('/\s+/', trim($line), 2), 2, '');
        $a = $rest === '' ? [] : explode(' | ', $rest);
        echo "> $line\n";
        try {
            switch ($cmd) {
                case 'query': rows(DB::query($a[0])); break;
                case 'query0': rows(DB::query($a[0], 0)); break;
                case 'prepared': rows(DB::prepared_query($a[0], array_map('param', array_slice($a, 1)))); break;
                case 'value': echo "  " . ex(DB::query($a[0])->value()) . "\n"; break;
                case 'column': echo "  " . ex(DB::query($a[0])->column($a[1] ?? null)) . "\n"; break;
                case 'map': echo "  " . ex(DB::query($a[0])->map()) . "\n"; break;
                case 'keyedColumn': echo "  " . ex(DB::query($a[0])->keyedColumn()) . "\n"; break;
                case 'record': echo "  " . ex(DB::query($a[0])->record()) . "\n"; break;
                case 'rewind':
                    $q = DB::query($a[0]);
                    foreach ($q as $r) { echo "  first " . ex($r) . "\n"; break; }
                    foreach ($q as $r) { echo "  again " . ex($r) . "\n"; break; }
                    break;
                case 'inline': echo "  " . DB::inline_parameters($a[0], array_map('param', array_slice($a, 1))) . "\n"; break;
                case 'placeholders': echo "  " . ex(DB::placeholders((int)$a[0])) . "\n"; break;
                case 'placeholdersJoin': echo "  " . ex(DB::placeholders(array_slice($a, 1), $a[0])) . "\n"; break;
                case 'escape': echo "  " . ex($conn->escapeString($a[0] ?? '')) . "\n"; break;
                case 'quote': echo "  " . ex($conn->quoteString($a[0] ?? '')) . "\n"; break;
                case 'ident': echo "  " . ex($conn->escapeIdentifier($a[0], $a[1] ?? '.')) . "\n"; break;
                case 'nullCheck': echo "  " . ex($conn->nullCheckClause($a[0], (bool)$a[1])) . "\n"; break;
                case 'nullSafe': echo "  " . ex($conn->nullSafeEqualsClause($a[0], $a[1])) . "\n"; break;
                case 'comparison':
                    $cs = $a[4] === 'null' ? null : (bool)$a[4];
                    echo "  " . ex($conn->comparisonClause($a[0], $a[1], (bool)$a[2], (bool)$a[3], $cs, (bool)$a[5])) . "\n"; break;
                case 'formattedDatetime': echo "  " . ex($conn->formattedDatetimeClause($a[0], $a[1])) . "\n"; break;
                case 'interval': echo "  " . ex($conn->datetimeIntervalClause($a[0], $a[1])) . "\n"; break;
                case 'difference': echo "  " . ex($conn->datetimeDifferenceClause($a[0], $a[1])) . "\n"; break;
                case 'concat': echo "  " . ex($conn->concatOperator()) . "\n"; break;
                case 'now': echo "  " . ex($conn->now()) . "\n"; break;
                case 'random': echo "  " . ex($conn->random()) . "\n"; break;
                case 'sortByField': echo "  " . ex($conn->sortByField($a[0], array_map('param', array_slice($a, 1)))) . "\n"; break;
                case 'version': echo "  " . ex((bool)preg_match('/^\d+\.\d+/', $conn->getVersion())) . "\n"; break;
                case 'server': echo "  " . ex($conn->getDatabaseServer()) . "\n"; break;
                case 'supports':
                    echo "  collations=" . ex($conn->supportsCollations()) . " timezone=" . ex($conn->supportsTimezoneOverride())
                        . " cte=" . ex($conn->supportsCteQueries()) . " cteRecursive=" . ex($conn->supportsCteQueries(true))
                        . " transactions=" . ex($conn->supportsTransactions()) . " savepoints=" . ex($conn->supportsSavepoints())
                        . " locks=" . ex($conn->supportsLocks()) . " modeRO=" . ex($conn->supportsTransactionMode('READ ONLY'))
                        . " modeX=" . ex($conn->supportsTransactionMode('X')) . "\n";
                    break;
                case 'searchEngineClass': echo "  " . get_class($conn) . "\n"; break;
                case 'affected': echo "  " . ex(DB::affected_rows()) . "\n"; break;
                case 'generatedID': echo "  " . ex(DB::get_generated_id($a[0])) . "\n"; break;
                case 'isActive': echo "  " . ex(DB::is_active()) . "\n"; break;
                case 'selected': echo "  " . ex($conn->getSelectedDatabase()) . "\n"; break;
                case 'databaseExists': echo "  " . ex($conn->databaseExists($a[0])) . "\n"; break;
                case 'databaseListHas': echo "  " . ex(in_array($a[0], $conn->databaseList())) . "\n"; break;
                case 'tstart': echo "  " . ex($conn->transactionStart($a[0] ?? false, $a[1] ?? false)) . "\n"; break;
                case 'tsave': echo "  " . ex($conn->transactionSavepoint($a[0])) . "\n"; break;
                case 'trollback': echo "  " . ex($conn->transactionRollback($a[0] ?? false)) . "\n"; break;
                case 'tend': echo "  " . ex($conn->transactionEnd()) . "\n"; break;
                case 'tdepth': echo "  " . ex($conn->transactionDepth()) . "\n"; break;
                case 'canLock': echo "  " . ex($conn->canLock($a[0])) . "\n"; break;
                case 'getLock': echo "  " . ex($conn->getLock($a[0], (int)($a[1] ?? 5))) . "\n"; break;
                case 'releaseLock': echo "  " . ex($conn->releaseLock($a[0])) . "\n"; break;
                case 'clearTable': $conn->clearTable($a[0]); echo "  ok\n"; break;
                // schema
                case 'createTable':
                    $fields = []; $indexes = [];
                    foreach (array_slice($a, 1) as $f) {
                        [$k, $v] = explode('=', $f, 2);
                        if (str_starts_with($k, '@')) {
                            preg_match('/^(\w+)\((.*)\)$/', $v, $m);
                            $indexes[substr($k, 1)] = ['type' => $m[1], 'columns' => explode(',', $m[2])];
                        } else { $fields[$k] = $v; }
                    }
                    echo "  " . ex($schema->createTable($a[0], $fields, $indexes)) . "\n"; break;
                case 'tableList': echo "  " . spec_list($schema->tableList()) . "\n"; break;
                case 'hasTable': echo "  " . ex($schema->hasTable($a[0])) . "\n"; break;
                case 'hasField': echo "  " . ex($schema->hasField($a[0], $a[1])) . "\n"; break;
                case 'fieldList': echo "  " . spec_list($schema->fieldList($a[0])) . "\n"; break;
                case 'indexList': echo "  " . spec_list($schema->indexList($a[0])) . "\n"; break;
                case 'createField': $schema->createField($a[0], $a[1], $a[2]); echo "  ok\n"; break;
                case 'alterField': $schema->alterField($a[0], $a[1], $a[2]); echo "  ok\n"; break;
                case 'renameField': $schema->renameField($a[0], $a[1], $a[2]); echo "  ok\n"; break;
                case 'renameTable': $schema->renameTable($a[0], $a[1]); echo "  ok\n"; break;
                case 'createIndex':
                    preg_match('/^(\w+)\((.*)\)$/', $a[2], $m);
                    $schema->createIndex($a[0], $a[1], ['type' => $m[1], 'columns' => explode(',', $m[2])]); echo "  ok\n"; break;
                case 'checkAndRepair': echo "  " . ex($schema->checkAndRepairTable($a[0])) . "\n"; break;
                case 'enumValues': echo "  " . ex($schema->enumValuesForField($a[0], $a[1])) . "\n"; break;
                case 'dbDataType': echo "  " . ex($schema->dbDataType($a[0])) . "\n"; break;
                case 'idColumn': echo "  " . ex($schema->IdColumn((bool)$a[0], (bool)($a[1] ?? true))) . "\n"; break;
                case 'sslConnect':
                    // new connection with ssl_* from the MySQL datadir: ca | keycert | all, flags (SS_DATABASE_FLAGS)
                    $d = '/usr/local/var/mysql/';
                    $p = DB::getConfig();
                    if ($a[0] !== 'keycert') { $p['ssl_ca'] = $d . 'ca.pem'; }
                    if ($a[0] !== 'ca') { $p['ssl_key'] = $d . 'client-key.pem'; $p['ssl_cert'] = $d . 'client-cert.pem'; }
                    \SilverStripe\Core\Environment::setEnv('SS_DATABASE_FLAGS', $a[1] ?? false);
                    try {
                        $c = DB::connect($p, 'ssl');
                        echo "  " . $c->query("SHOW STATUS LIKE 'Ssl_version'")->record()['Value'] . " "
                            . $c->query("SHOW STATUS LIKE 'Ssl_cipher'")->record()['Value'] . "\n";
                    } finally { \SilverStripe\Core\Environment::setEnv('SS_DATABASE_FLAGS', false); }
                    break;
                default: echo "  ? $cmd\n";
            }
        } catch (\Throwable $e) {
            echo "  error " . get_class($e) . ": " . $e->getMessage() . "\n";
        }
    }
});
