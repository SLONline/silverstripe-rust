<?php
// RequestHandler routing for tools/routing-compare.sh: for every RequestHandler class, its method
// table (class and extension instances) and, per URL, findAction(), the action, hasAction() and
// checkAccessAction() of an anonymous visitor. One JSON line per class.
chdir(getenv('SS_PHP')); require 'vendor/autoload.php';
$k = new SilverStripe\Core\CoreKernel(BASE_PATH); $k->boot(false);
use SilverStripe\Control\HTTPRequest; use SilverStripe\Control\RequestHandler; use SilverStripe\Core\ClassInfo;
use SilverStripe\Core\Config\Config;
$urls = file($argv[1], FILE_IGNORE_NEW_LINES);
function table($class, $ext) {
  $t = [];
  foreach ((new ReflectionClass($class))->getMethods() as $m) {
    $t[strtolower($m->getName())] = [$m->isPublic(), $m->getDeclaringClass()->getName(), $ext];
  }
  return $t;
}
foreach (ClassInfo::subclassesFor(RequestHandler::class) as $class) {
  $rc = new ReflectionClass($class);
  if ($rc->isAbstract()) continue;
  $h = $rc->newInstanceWithoutConstructor();
  $init = function () { $this->brokenOnConstruct = false; };
  $init->call($h);
  $tables = [table($class, false)];
  foreach ($h->getExtensionInstances() as $e) $tables[] = table(get_class($e), true);
  // candidate URLs: the shared list plus each allowed action of the class
  $mine = $urls;
  $aa = Config::inst()->get($class, 'allowed_actions');
  if (is_array($aa)) foreach ($aa as $kk => $v) { $mine[] = is_numeric($kk) ? $v : $kk; $mine[] = (is_numeric($kk) ? $v : $kk) . '/5/extra'; }
  $res = [];
  foreach ($mine as $u) {
    $r = new HTTPRequest('GET', $u);
    $find = (fn($r) => $this->findAction($r))->call($h, $r);
    $row = [$u, $find];
    if ($find) {
      $action = $find['action'];
      if ($action == 'handleAction') $action = '$Action';
      if ($action[0] == '$') $action = str_replace('-', '_', $r->latestParam(substr($action, 1)) ?? '');
      if (!$action) $action = 'index';
      try { $has = $h->hasAction($action); } catch (Throwable $e) { $has = 'E:' . $e->getMessage(); }
      try { $acc = $h->checkAccessAction($action); } catch (Throwable $e) { $acc = 'E:' . $e->getMessage(); }
      $row = [$u, $find, $action, $has, $acc, $r->allParsed(), $r->remaining(), $r->isEmptyPattern($find['rule'])];
    }
    $res[] = $row;
  }
  echo json_encode([$class, $tables, $res], JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE), "\n";
}
