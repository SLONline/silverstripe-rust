<?php
// PHP intl Locale::getDisplay* of edge inputs for intl_locale::tests::display_names_like_php_tsv:
// php testdata/gen_display_names.php > /tmp/dn.tsv; SS_DISPLAY_NAMES_TSV=/tmp/dn.tsv cargo test -p silverstripe-framework --lib display_names_like_php_tsv -- --ignored --nocapture
$base = $argv[1] ?? __DIR__ . '/../../../../../../../ss-php';
require "$base/vendor/autoload.php";
$kernel = new SilverStripe\Core\CoreKernel($base); $kernel->boot(false);
$cfg = SilverStripe\i18n\Data\Intl\IntlLocales::config();
$vals = array_keys($cfg->get('locales'));
foreach (array_keys($cfg->get('languages')) as $l) $vals[] = $l;
$edge = ['', 'en_US_POSIX', 'zh_Hant_TW', 'sr_Latn_RS', 'xx_ZZ', 'und', 'sk_UK', 'de__1901', 'es_419', 'sk_sk', 'EN-us',
 'de@currency=EUR', 'de@CURRENCY=EUR', 'de@currency=eur', 'de@currency', 'de@;currency=EUR', 'de@ currency = USD ;collation=phonebook',
 'de_DE@collation=phonebook;calendar=islamic-civil', 'ja_JP@calendar=japanese', 'th_TH@numbers=thai', 'en@x=foo', 'en@a=;b=c',
 'sk@calendar=gregorian;calendar=buddhist', 'de@=EUR', 'de@numbers=latn;numbers=arab',
 'eng', 'deu', 'deu_DEU', 'sk_SVK', 'slk_SVK', 'fra_FRA', 'zho_Hant_TWN', 'eng_USA_POSIX', 'abc_ABC', 'ger', 'fre', 'chi',
 'x-foo', 'x_foo', 'i-klingon', 'I-KLINGON', 'i-default', 'art-lojban', 'zh-min-nan', 'zh-guoyu', 'sgn-BE-FR', 'en-GB-oed', 'no-bok', 'cel-gaulish', 'i-enochian', 'zh-cmn-Hans',
 'sk-SK-POSIX-x-foo', 'sk-SK-1901-x-a', 'sk-u-va-posix', 'sk-u-tz-usnyc', 'sk-u-tz-uslax', 'sk_x_foo', 'sk-a', 'sk-SK-x', 'sk-SK-abc-a-foo',
 'sk-SK-x-foo-bar', 'sk-SK-u-ca-buddhist', 'sk-u-attr-ca-gregory', 'sk-u-b-a-ca-gregory', 'sk-u-a-a', 'sk-u-ca', 'sk-u-co-phonebk-nu-arab',
 'de-u-cu-eur', 'de-u-cu-usd-ca-islamic-civil', 'en-u-kr-latn-digit', 'en-u-vt-0061-0062', 'en-u-rg-skzzzz', 'en-u-ks-level2', 'en-u-kk',
 'en-a-bc-b-de', 'en-a-bc-a-de', 'en-b-xyz-a-abc', 'en-x-lvariant-posix', 'en-US-x-lvariant-posix', 'ja-x-lvariant-a-b', 'en-Latn-US-1901-1996-x-a',
 'en-US-1901-1901-x-a', 'zh-yue-HK-x-a', 'zh-cmn-yue-x-a', 'und-x-foo', 'und-a-foo', 'und-US-a-foo', 'en-x', 'en-x-', 'en--x-a', 'a-b', 'x-a-b', 'q-b',
 'en_US.UTF-8', 'en_US.UTF-8@euro', 'de_DE@euro', 'sk@posix', 'sk_SK@ab-cd,ef', 'sk__@a=b', 'sk___x', 'sk_SK_', 'sk-', '-sk', '_SK', '__POSIX', '@x=y',
 '123', '12_SK', 'sk_123', 'sk_Latn', 'sk_latn_sk', 'sk_Abcde_SK', 'sk_AB_CD_EF', 'in_ID', 'iw_IL', 'ji', 'jw', 'sk_BU', 'sk_CS', 'sk_YU', 'sk_ZR', 'sk_DD', 'sk_SU', 'sk_FX', 'sk_TP', 'sk_AN', 'sk_NH',
 'en_US_POSIX@currency=USD', 'en-US-POSIX', 'en-POSIX', 'de-1901', 'de_1901', 'de-DE-1996', 'sl-rozaj-biske', 'ca-valencia', 'hy-arevmda', 'zh_Hans', 'zh_Hant', 'zh-Hant-HK', 'yue', 'nds_NL', 'en_150', 'es_419_x',
 str_repeat('a', 157), str_repeat('a', 158), 'sk-u-'.str_repeat('ab-', 60).'cd',
];
$vals = array_merge($vals, $edge);
$f = fn($v) => $v === false ? '<false>' : $v;
foreach (['sk_SK','de_DE','fr_FR','ja','zh_CN','ar','ru','en_GB','cs_CZ','pl','hu','es','pt_BR','it','nl','en_US','xx', 'zh_Hant_TW', 'ko'] as $d)
  foreach ($vals as $v) echo "$v\t$d\t", $f(Locale::getDisplayName($v,$d)), "\t", $f(Locale::getDisplayLanguage($v,$d)), "\t", $f(Locale::getDisplayRegion($v,$d)), "\t", $f(Locale::getDisplayScript($v,$d)), "\t", $f(Locale::getDisplayVariant($v,$d)), "\n";
