<?php
chdir(getenv('SS_PHP')); require 'vendor/autoload.php';
$k = new SilverStripe\Core\CoreKernel(BASE_PATH); $k->boot(false);
use SilverStripe\View\Parsers\URLSegmentFilter; use SilverStripe\Assets\FileNameFilter; use SilverStripe\Assets\FolderNameFilter;
foreach (file($argv[1], FILE_IGNORE_NEW_LINES) as $c) {
  $c = str_replace('\t', "\t", $c);
  $u = URLSegmentFilter::create(); $m = URLSegmentFilter::create(); $m->setAllowMultibyte(true);
  $f = FileNameFilter::create(); $d = FolderNameFilter::create();
  $fn = $f->filter($c); $dn = $d->filter($c);
  // getDefaultName is random: mask it
  if (preg_match('/^[0-9a-f]{13}/', $fn) && !preg_match('/^[0-9a-f]{13}/', $c)) $fn = 'UNIQ' . substr($fn, 13);
  if (preg_match('/^[0-9a-f]{13}/', $dn) && !preg_match('/^[0-9a-f]{13}/', $c)) $dn = 'UNIQ' . substr($dn, 13);
  echo json_encode([$c, $u->filter($c), $m->filter($c), $fn, $dn], JSON_UNESCAPED_UNICODE|JSON_UNESCAPED_SLASHES), "\n";
}
