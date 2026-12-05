<?php
// Random PHP values for the igbinary comparison (tools/igbinary-compare.sh): one JSON line a value with
// serialize() and igbinary_serialize() of it (after an unserialize(), as a cache value is), base64.
// Usage: php igbinary-gen.php N SEED
class Foo { public $a = 1; protected $b = 'x'; private $c = 'Foo'; public $d; }
class Bar extends Foo { private $c = 'Bar'; public $e = []; }
class Data { public array $items = []; public function __serialize(): array { return ['items' => $this->items, 'n' => count($this->items)]; } public function __unserialize(array $a): void { $this->items = $a['items']; } }
class Old implements Serializable { public $s = ''; function serialize() { return $this->s; } function unserialize($s) { $this->s = $s; } }
[, $n, $seed] = $argv + [null, 1000, 1];
mt_srand((int) $seed);
$words = ['', 'a', 'Foo', 'x', 'çéüß', "\0*\0b", 'silverstripe', '0', '123', 'key'];
function str_val() {
    global $words;
    return match (mt_rand(0, 4)) {
        0, 1 => $words[mt_rand(0, count($words) - 1)],
        2 => random_bytes(mt_rand(1, 20)),
        3 => str_repeat(chr(mt_rand(97, 122)), mt_rand(0, 20) ? [1, 255, 256, 300][mt_rand(0, 3)] : [65535, 65536, 70000][mt_rand(0, 2)]),
        4 => (string) mt_rand(),
    };
}
function int_val() {
    $m = [0, 1, 255, 256, 65535, 65536, 0xffffffff, 0x100000000, PHP_INT_MAX][mt_rand(0, 8)];
    $v = mt_rand(0, 2) ? $m + mt_rand(-2, 2) : $m;
    if ($v > PHP_INT_MAX || is_float($v)) $v = PHP_INT_MAX;
    return mt_rand(0, 1) ? $v : ($v === PHP_INT_MAX && mt_rand(0, 1) ? PHP_INT_MIN : -$v);
}
function float_val() {
    return [0.0, -0.0, 0.1, 1/3, 1e15, 1e16, 1e17, 1e18, 1e-4, 1e-5, 1.5e300, 5e-324, INF, -INF, NAN, 2.5, -1e20, mt_rand() / mt_getrandmax(), mt_rand() * 1e10, mt_rand() / 1e12][mt_rand(0, 19)];
}
function value($depth, &$objects) {
    $t = mt_rand(0, $depth > 3 ? 5 : 11);
    switch ($t) {
        case 0: return null;
        case 1: return (bool) mt_rand(0, 1);
        case 2: case 3: return int_val();
        case 4: return float_val();
        case 5: return str_val();
        case 6: case 7:
            $a = [];
            for ($i = mt_rand(0, $depth ? 5 : [3, 5, 300][mt_rand(0, 2)]); $i > 0; $i--) {
                $k = mt_rand(0, 2) ? str_val() : int_val();
                $a[$k] = value($depth + 1, $objects);
            }
            return $a;
        case 8:
            if ($objects && mt_rand(0, 1)) return $objects[mt_rand(0, count($objects) - 1)];
            $o = [new stdClass, new Foo, new Bar, new Data, @new Old][mt_rand(0, 4)];
            if ($o instanceof stdClass) { for ($i = mt_rand(0, 3); $i > 0; $i--) $o->{"p" . bin2hex(str_val())} = value($depth + 1, $objects); }
            elseif ($o instanceof Data) { $o->items = (array) value($depth + 1, $objects); }
            elseif ($o instanceof Old) { $o->s = str_val(); }
            else { $o->d = value($depth + 1, $objects); }
            $objects[] = $o;
            return $o;
        case 9:
            // PHP references
            $x = value($depth + 1, $objects);
            $a = [&$x, value($depth + 1, $objects), &$x];
            if (mt_rand(0, 1)) $a[] = &$x;
            return $a;
        default:
            return [value($depth + 1, $objects), value($depth + 1, $objects)];
    }
}
$mutate = ($argv[3] ?? '') === 'mutate';
for ($i = 0; $i < $n; $i++) {
    $objects = [];
    if ($mutate) {
        // damaged igbinary: cut, a byte replaced, a byte added; igbinary_unserialize()'s warning or value
        $ig = igbinary_serialize(unserialize(serialize(value(2, $objects))));
        $p = mt_rand(0, strlen($ig));
        $in = [substr($ig, 0, $p), substr_replace($ig, chr(mt_rand(0, 255)), min($p, strlen($ig) - 1), 1), substr_replace($ig, chr(mt_rand(0, 255)), $p, 0)][mt_rand(0, 2)];
        error_clear_last();
        try {
            $v = @igbinary_unserialize($in);
        } catch (\Error $e) {
            // (damaged references can make it recurse without end)
            continue;
        }
        $e = error_get_last();
        echo json_encode(['in' => base64_encode($in), 'msg' => $v === null && $e ? $e['message'] : null, 'back' => $v === null ? null : base64_encode(@serialize($v))]), "\n";
        continue;
    }
    $v = value(0, $objects);
    $ser = @serialize($v);
    $v = @unserialize($ser);
    $ser = @serialize($v);
    echo json_encode(['ser' => base64_encode($ser), 'ig' => base64_encode(@igbinary_serialize($v)), 'back' => base64_encode(@serialize(@igbinary_unserialize(@igbinary_serialize($v))))]), "\n";
}
