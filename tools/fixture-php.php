<?php
chdir($argv[1]); require "vendor/autoload.php";
use SilverStripe\Core\CoreKernel; use SilverStripe\Dev\YamlFixture; use SilverStripe\Dev\FixtureFactory;
$k = new CoreKernel(getcwd()); $k->boot();
$f = new FixtureFactory();
try { (new YamlFixture($argv[2]))->writeInto($f); } catch (Throwable $e) { echo "ERROR ", $e->getMessage(), "\n"; }
foreach ($f->getFixtures() as $c => $ids) foreach ($ids as $i => $id) echo "$c $i $id\n";
