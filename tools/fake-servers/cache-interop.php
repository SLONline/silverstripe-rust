<?php
// The PHP side of the Rust cache interop tests: Symfony Psr16Cache over MemcachedAdapter or RedisAdapter
// (with Predis, from PREDIS_AUTOLOAD) on a fake server.
// Usage: cache-interop.php memcached|redis write|read|clear DSN NAMESPACE [KEY ...]
// write: stores the values below and prints {key: serialize(value)}; read: prints {key: serialize(value)
// or null for a miss}; clear: clear() and prints true/false.
require getenv('SS_PHP') . '/vendor/autoload.php';

if (getenv('PREDIS_AUTOLOAD')) {
    require getenv('PREDIS_AUTOLOAD');
}

use Symfony\Component\Cache\Adapter\MemcachedAdapter;
use Symfony\Component\Cache\Adapter\RedisAdapter;
use Symfony\Component\Cache\Psr16Cache;

[, $type, $mode, $dsn, $ns] = $argv;
$keys = array_slice($argv, 5);
$pool = $type === 'redis'
    ? new RedisAdapter(RedisAdapter::createConnection($dsn, ['lazy' => true]), $ns, 0)
    : new MemcachedAdapter(MemcachedAdapter::createConnection($dsn), $ns, 0);
$cache = new Psr16Cache($pool);
$out = [];
if ($mode === 'write') {
    $values = [
        'php_str' => 'hello çéüß',
        'php_int' => 42,
        'php_float' => 1.5,
        'php_false' => false,
        'php_null' => null,
        'php_array' => ['a' => 1, 2 => [true, 'x']],
        'php_big' => str_repeat('silverstripe ', 1000),
        'php_long_key_' . str_repeat('x', 300) => 'long',
        'php space' => 'spaced',
        'php_zero' => '0',
        'php_empty' => '',
    ];
    foreach ($values as $k => $v) {
        $cache->set($k, $v);
        $out[$k] = serialize($v);
    }
    $cache->set('php_expired', 'gone', -1);
    $cache->setMultiple(['php_multi1' => 'm1', 'php_multi2' => [1]], 100);
    $out['php_multi1'] = serialize('m1');
    $out['php_multi2'] = serialize([1]);
} elseif ($mode === 'read') {
    foreach ($keys as $k) {
        $out[$k] = $cache->has($k) ? serialize($cache->get($k)) : null;
    }
} else {
    $out = $cache->clear();
}
echo json_encode($out);
