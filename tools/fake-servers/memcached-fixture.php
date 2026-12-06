<?php
// fixture: where and how PHP's memcached ext stores values (server, flags, payload)
require (getenv('SS_PHP') ?: __DIR__ . '/../../../ss-php') . '/vendor/autoload.php';
use Symfony\Component\Cache\Adapter\MemcachedAdapter;
mt_srand(42);
// the fake servers (MEMC_PORTS, three of them)
[$A, $B, $C] = array_map('intval', explode(',', getenv('MEMC_PORTS') ?: '21211,21212,21213'));
function dump($port) { $f = fsockopen('127.0.0.1', $port); fwrite($f, "stats dump\r\n"); $j = fgets($f); fclose($f); return json_decode($j, true); }
function flushall() { foreach ([$GLOBALS['A'], $GLOBALS['B'], $GLOBALS['C']] as $p) { $f = fsockopen('127.0.0.1', $p); fwrite($f, "flush_all\r\n"); fgets($f); fclose($f);} }
$configs = [
  'plain' => "memcached:?host[127.0.0.1:$A]&host[127.0.0.1:$B]&host[127.0.0.1:$C]",
  'weighted' => "memcached:?host[127.0.0.1:$A]=1&host[127.0.0.1:$B]=3&host[127.0.0.1:$C]=2",
  'one' => "memcached://127.0.0.1:$B",
  'zlib' => "memcached://127.0.0.1:$B?compression_type=zlib",
  'zlib9' => "memcached://127.0.0.1:$B?compression_type=zlib&compression_level=9",
];
$out = [];
foreach ($configs as $name => $dsn) {
  flushall();
  $c = MemcachedAdapter::createConnection($dsn);
  $vals = [];
  for ($i = 0; $i < 150; $i++) {
    $key = 'k' . $i . '_' . bin2hex(random_bytes(mt_rand(1, 20)));
    $kind = $i % 5;
    $len = [10, 1999, 2000, 5000, 120000][$kind] + mt_rand(0, 50);
    $v = '';
    while (strlen($v) < $len) { $v .= mt_rand(0, 3) ? str_repeat(chr(mt_rand(97, 102)), mt_rand(1, 40)) : substr(md5((string) mt_rand()), 0, mt_rand(1, 32)); }
    if ($i % 7 == 0) $v = random_bytes($len);
    $v = substr($v, 0, $len);
    $c->set($key, $v, 0);
    $vals[$key] = $v;
  }
  $where = [];
  foreach ([$A, $B, $C] as $p) foreach (dump($p) as $k => $it) $where[$k] = [$p, $it[0], $it[1]];
  foreach ($vals as $k => $v) $out[] = ['config' => $name, 'dsn' => $dsn, 'key' => $k, 'value' => bin2hex($v), 'port' => $where[$k][0], 'flags' => $where[$k][1], 'payload' => $where[$k][2]];
}
file_put_contents($argv[1], json_encode($out));
echo count($out), "\n";
