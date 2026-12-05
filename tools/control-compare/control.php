<?php
// Director / Controller / HTTPRequest helpers for tools/control-compare.sh: one JSON line per URL
chdir(getenv('SS_PHP')); require 'vendor/autoload.php';
$k = new SilverStripe\Core\CoreKernel(BASE_PATH); $k->boot(false);
use SilverStripe\Control\Director; use SilverStripe\Control\Controller; use SilverStripe\Control\HTTPRequest;
use SilverStripe\Core\Injector\Injector;
$req = new HTTPRequest('GET', 'some/page'); $req->addHeader('Host', 'localhost:8150'); $req->setScheme('http');
Injector::inst()->registerService($req, HTTPRequest::class);
$patterns = file($argv[2], FILE_IGNORE_NEW_LINES);
// the rules loop of Director::handleRequest()
function route($u) {
  $request = new HTTPRequest('GET', $u);
  foreach (Director::config()->uninherited('rules') as $pattern => $controllerOptions) {
    $arguments = $request->match($pattern, true);
    if ($arguments == false) continue;
    if (is_string($controllerOptions)) {
      $controllerOptions = substr($controllerOptions, 0, 2) == '->' ? ['Redirect' => substr($controllerOptions, 2)] : ['Controller' => $controllerOptions];
    }
    $request->setRouteParams($controllerOptions);
    $arguments = array_merge($controllerOptions, $arguments);
    if (isset($controllerOptions['_PopTokeniser'])) $request->shift($controllerOptions['_PopTokeniser']);
    $args = []; foreach ($arguments as $k => $v) $args[] = [(string)$k, (string)$v];
    if (isset($arguments['Redirect'])) return [$pattern, 'Redirect', (string)$arguments['Redirect'], $request->remaining()];
    return [$pattern, (string)$arguments['Controller'], $args, $request->remaining()];
  }
  return null;
}
foreach (file($argv[1], FILE_IGNORE_NEW_LINES) as $u) {
  $r = new HTTPRequest('GET', $u);
  $m = [];
  foreach ($patterns as $p) {
    $r2 = new HTTPRequest('GET', $u);
    $res = $r2->match($p, true);
    $m[] = $res === false ? false : [array_map(fn($v) => $v === null ? null : (string)$v, $res), $r2->remaining(), $r2->allParsed(), $r2->allParams()];
  }
  $server = ['REQUEST_URI' => $u, 'REQUEST_METHOD' => 'get', 'HTTP_X_REQUESTED_WITH' => 'XMLHttpRequest', 'HTTP_ACCEPT_LANGUAGE' => 'sk', 'HTTP_AUTHORIZATION' => 'Basic dXNlcjpwYXNz', 'CONTENT_TYPE' => 'text/plain', 'HTTPS' => 'off', 'REMOTE_ADDR' => '10.1.1.1'];
  $b = SilverStripe\Control\HTTPRequestBuilder::createFromVariables(['_SERVER' => $server, '_GET' => [], '_POST' => []], '');
  $built = [$b->getURL(true), $b->httpMethod(), $b->getScheme(), $b->getIP(), $b->getHeaders()];
  $pu = @parse_url($u);
  if (is_array($pu) && isset($pu['port'])) $pu['port'] = (int)$pu['port'];
  echo json_encode([
    $u, Director::is_absolute_url($u), Director::is_relative_url($u), Director::is_root_relative_url($u), Director::is_site_url($u),
    Director::absoluteURL($u), Director::absoluteURL($u, Director::ROOT), Director::makeRelative($u),
    Controller::normaliseTrailingSlash($u), Controller::join_links('admin/pages', $u), Controller::join_links($u, 'edit?x=2'),
    $pu === false ? false : $pu, $r->getURL(), $r->getURL(true), $r->getExtension(), $r->remaining(), $r->isMedia(), $m, $built, route($u),
  ], JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE), "\n";
}
echo json_encode(['host' => Director::host(), 'protocol' => Director::protocol(), 'baseURL' => Director::baseURL(), 'absoluteBaseURL' => Director::absoluteBaseURL(), 'hostName' => Director::hostName(), 'port' => Director::port(), 'publicFolder' => Director::publicFolder()], JSON_UNESCAPED_SLASHES), "\n";
