<?php
// The outputs of symfony/dom-crawler (ss-php vendor) for the cases of cases.json, as JSON
// usage: php fixture.php /path/to/ss-php cases.json
ini_set('display_errors', 'stderr');
require $argv[1] . '/vendor/autoload.php';

use Symfony\Component\DomCrawler\Crawler;

function attempt(callable $f)
{
    try {
        return ['ok' => $f()];
    } catch (\Throwable $e) {
        return ['err' => $e->getMessage()];
    }
}

function names(Crawler $c): array
{
    return array_map(fn ($n) => $n->nodeName, iterator_to_array($c));
}

function evalValue($v)
{
    if ($v instanceof Crawler) {
        return ['crawler' => names($v)];
    }
    return array_map(fn ($x) => is_float($x) ? ['num' => $x] : (is_bool($x) ? ['bool' => $x] : ['str' => (string) $x]), $v);
}

$cases = json_decode(file_get_contents($argv[2]), true);
$out = [];
$c = new Crawler($cases['page'], $cases['uri']);
$out['baseHref'] = $c->getBaseHref();
foreach ($cases['xpaths'] as $xp) {
    $f = $c->filterXPath($xp);
    $r = ['count' => count($f)];
    $r['nodeName'] = attempt(fn () => $f->nodeName());
    $r['text'] = attempt(fn () => $f->text());
    $r['textRaw'] = attempt(fn () => $f->text(null, false));
    $r['textDefault'] = attempt(fn () => $f->text('def'));
    $r['innerText'] = attempt(fn () => $f->innerText());
    $r['innerTextRaw'] = attempt(fn () => $f->innerText(false));
    $r['html'] = attempt(fn () => $f->html());
    $r['htmlDefault'] = attempt(fn () => $f->html('def'));
    $r['outerHtml'] = attempt(fn () => $f->outerHtml());
    $r['attrClass'] = attempt(fn () => $f->attr('class'));
    $r['attrDefault'] = attempt(fn () => $f->attr('nope', 'd'));
    $r['siblings'] = attempt(fn () => names($f->siblings()));
    $r['nextAll'] = attempt(fn () => names($f->nextAll()));
    $r['previousAll'] = attempt(fn () => $f->previousAll()->extract(['_name', 'class']));
    $r['ancestors'] = attempt(fn () => names($f->ancestors()));
    $r['children'] = attempt(fn () => names($f->children()));
    $r['childrenSel'] = attempt(fn () => names($f->children('b')));
    $r['matches'] = attempt(fn () => $f->matches('div'));
    $r['closest'] = attempt(fn () => $f->closest('div') ? 1 : 0);
    $r['filter'] = attempt(fn () => count($f->filter('div')));
    $r['extract1'] = $f->extract(['_text']);
    $r['extract3'] = attempt(fn () => $f->extract(['_name', 'class', '_text']));
    $r['first'] = names($f->first());
    $r['last'] = names($f->last());
    $r['eq1'] = names($f->eq(1));
    $r['slice'] = [names($f->slice(1)), names($f->slice(1, 1)), names($f->slice(-2)), names($f->slice(0, -1)), names($f->slice(10))];
    $r['each'] = $f->each(fn (Crawler $n, $i) => $i . ':' . $n->nodeName());
    $r['reduce'] = names($f->reduce(fn (Crawler $n, $i) => $i % 2 === 0));
    $r['link'] = attempt(fn () => [$f->link('post')->getUri(), $f->link('post')->getMethod()]);
    $r['links'] = attempt(fn () => array_map(fn ($l) => [$l->getUri(), $l->getMethod()], $f->links()));
    $r['image'] = attempt(fn () => [$f->image()->getUri(), $f->image()->getMethod()]);
    $r['images'] = attempt(fn () => array_map(fn ($l) => $l->getUri(), $f->images()));
    $r['form'] = attempt(fn () => $f->form()->getUri());
    $r['filterInside'] = names($f->filterXPath('descendant::b | //i | self::li | ./text()'));
    $out['xpaths'][$xp] = $r;
}
foreach ($cases['selects'] as [$kind, $value]) {
    $f = match ($kind) {
        'link' => $c->selectLink($value),
        'image' => $c->selectImage($value),
        'button' => $c->selectButton($value),
    };
    $out['selects'][] = $f->extract(['_name', 'id', 'name']);
}
foreach ($cases['evals'] as $e) {
    $out['evals'][] = attempt(fn () => evalValue($c->filterXPath('//li')->evaluate($e)));
}
$out['evalEmpty'] = attempt(fn () => evalValue((new Crawler())->evaluate('1')));
foreach ($cases['literals'] as $l) {
    $out['literals'][] = Crawler::xpathLiteral($l);
}
foreach ($cases['contents'] as [$content, $type]) {
    $x = new Crawler();
    $x->addContent($content, $type);
    $out['contents'][] = [
        'count' => count($x),
        'names' => names($x),
        'items' => $x->filterXPath('//item | //p')->extract(['_text', '_name', 'a']),
        'html' => attempt(fn () => $x->html()),
    ];
}
foreach ($cases['bases'] as [$html, $uri, $base]) {
    $out['bases'][] = attempt(function () use ($html, $uri, $base) {
        $b = new Crawler($html, $uri, $base);
        return [$b->getBaseHref(), attempt(fn () => $b->filterXPath('//a')->link()->getUri()), attempt(fn () => $b->filterXPath('//img')->image()->getUri())];
    });
}
$two = new Crawler('<p>a</p>');
$out['twoDocs'] = attempt(fn () => $two->addHtmlContent('<p>b</p>'));
$out['clear'] = (function () {
    $x = new Crawler('<p>a</p>');
    $x->clear();
    $x->addHtmlContent('<i>b</i>');
    return names($x);
})();
echo json_encode($out, JSON_PRETTY_PRINT | JSON_UNESCAPED_UNICODE | JSON_UNESCAPED_SLASHES), "\n";
