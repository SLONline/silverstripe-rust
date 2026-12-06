#!/usr/bin/env python3
"""Generate tools/htmlpurifier-libxml-cases.txt: inputs of DOMDocument::loadHTML for
tools/htmlpurifier-libxml-compare.sh. Every HTML fragment of the purify case files is wrapped
the way HTMLPurifier_Lexer_DOMLex::wrapHTML wraps it, followed by parser edge cases.
Usage: gen-libxml-cases.py > tools/htmlpurifier-libxml-cases.txt
"""
import json
import os

ROOT = os.path.join(os.path.dirname(__file__), '..', '..')
XHTML = ('-//W3C//DTD XHTML 1.0 Transitional//EN', 'http://www.w3.org/TR/xhtml1/DTD/xhtml1-transitional.dtd')
STRICT = ('-//W3C//DTD HTML 4.01//EN', 'http://www.w3.org/TR/html4/strict.dtd')


def wrap(html, doctype=XHTML, div=True):
    ret = ''
    if doctype:
        ret += '<!DOCTYPE html '
        if doctype[0]:
            ret += 'PUBLIC "%s" ' % doctype[0]
        if doctype[1]:
            ret += '"%s" ' % doctype[1]
        ret += '>'
    ret += '<html><head><meta http-equiv="Content-Type" content="text/html; charset=utf-8" /></head><body>'
    ret += ('<div>' if div else '') + html + ('</div>' if div else '') + '</body></html>'
    return ret


cases = []
seen = set()
for f in ('tools/htmlpurifier-cases.txt', 'tools/htmlpurifier-cases-upstream.txt'):
    for line in open(os.path.join(ROOT, f), encoding='utf-8').read().split('\n'):
        if not line.strip() or line.startswith('#'):
            continue
        html = json.loads(line.split('\t', 1)[1])
        if html in seen:
            continue
        seen.add(html)
        cases.append((0, wrap(html)))

EDGE = [
    '', ' ', '  <b> </b> <p> x', 'a\n\n<p>\n</p>\n', '<b>x</b> <i>y</i>', '<ul> <li>a</li> </ul>',
    '<table> <tr> <td> a </td> </tr> </table>', '<!-- c --> <b>x</b>', '<p><!--a--> </p>',
    '<script>a</b>c</script>', '<script><!-- x --></script>', '<style>p{}</style>', '<script></script>',
    '<script>a<b>c</script>after', '<style>x</style', '<textarea><b>t</b></textarea>',
    '<foo:bar x:y=1>t</foo:bar>', '<xml:a>q</xml:a><a:b:c>z</a:b:c><p:>w</p:>', '<:x>y</:x><_a>b</_a><.a>c',
    '<input disabled checked=x foo selected=>', '<a href=x title=\'q\' alt="z" name= v>t</a>',
    '<a b=1 b=2 B=3>', '<a "x"=1 =y z>t</a>', '<a href="x>y">t</a>', '<a href=x/>t', '<br/><hr /><img src=x/>',
    'a &amp &ampx; &#0; &#xD800; <a title="x&#0;y">', '&#65;&#x42;&#x;&#;&#a &#1114112; &#xFFFE;',
    '&nbsp;&copy&copy;&unknown;&;& &1 &a.b;', '<a title="&nbsp;&lt;&#65;&bogus;&;&">t</a>',
    '<?php echo 1 ?>z<?é x>y', '<?xml version="1.0"?>x', '<?>z', '<? a',
    '</div>after<p>q', '</div></body></html><p>outside', '</div></body></html>text only', '</body>x',
    '<html><body>nested</body></html>', '<head><title>t</title></head>x', '<body class=x>y</body>',
    '<title>t</title><meta charset=latin1><link rel=x>z', '<base href=x><style>s</style>',
    '<frameset><frame></frameset>', '<noframes>n</noframes>',
    '<!DOCTYPE foo>x', '<!doctype html>y', '<!x>z<!-->a<!--->b<!-- c --!>d<!-- e',
    '<!-- a -- b -->c', '<!---->', '<p>a<p>b<div>c<p>d</div>', '<table><tr><td>a<td>b<tr><td>c</table>',
    '<td>x</td>', '<tr><td>y', '<li>a<li>b', '<dl><dt>a<dd>b<dt>c</dl>', '<option>a<option>b',
    '<select><option>a<optgroup><option>b</select>', '<form><form>x</form></form>',
    '<a><a>x</a></a>', '<b><p>x</b>y</p>', '<i><b>x</i>y</b>', '<font><td>x</font>',
    '<h1><h2>x</h1></h2>', '<pre><b>x</pre>', '<address><p>x', '<ul><ol>x</ul></ol>',
    '<span></span><b/>x<i />y', '<div/>x', '<p/>y', '<table/>z', '<td/>q',
    '<b>x</div>y</b>', '</td></tr>x', '</table>x', '</p>x', '</br>x', '</x>y', '</>z', '</ b>', '</b x>',
    '< b>x', '<1>y', '<-a>', 'a<b', 'a<', 'a&', 'a&#', '&#x', 'x<b', '<b', '<b ', '<b x', '<b x=', '<b x="',
    '<a\n href\n=\n"x"\n>t</a>', '<A HREF="X">Up</A>', '<IMG SRC=x>', '<Br>', '<sCrIpT>a</ScRiPt>',
    'xéy<b>ž</b>', '<a title="é">中</a>', '<é>', '&é;', '<?中 x>y',
    '<b>' + 'x' * 1500 + '</b>', ' ' * 1200 + '<b>x</b>', '<p>' + ' ' * 1100 + 'a</p>',
    '<script>' + 'y' * 2500 + '</script>', '<a title="' + 'z' * 300 + '">t</a>',
    '<' + 'a' * 150 + ' x=1>t', '</' + 'b' * 120 + '>',
    '<div>' * 300 + 'deep' + '</div>' * 300, '<b>' * 260 + 'x', '<i><b>' * 140 + 'y',
    '<embed src=x><param name=a><area><col><wbr><keygen>', '<isindex><basefont>',
    '<object><param name=a></object>', '<map><area></map>', '<colgroup><col></colgroup>',
    '<div><p>a</div>b', '<center><p>x</center>', '<blockquote><p>x</blockquote>y',
    '<noscript>a</noscript>', '<iframe>x</iframe>', '<xmp><b></xmp>', '<listing>x', '<plaintext>y',
]
for h in EDGE:
    cases.append((0, wrap(h)))
for h in ('  <b> </b> <p> x', '</div> <b>x</b> \n <i>y</i>', '</div>\n\n', ' x '):
    cases.append((0, wrap(h, STRICT)))
    cases.append((0, wrap(h, None)))
    cases.append((256, wrap(h)))
    cases.append((256, wrap(h, STRICT)))
for h in ('<div>' * 300 + 'deep', '<b>' * 300):
    cases.append((524288, wrap(h)))
cases.append((0, wrap('x', ('', 'http://example.com/a.dtd'))))
cases.append((0, wrap('x', ('-//W3C//DTD HTML 4.01//EN', ''))))
cases.append((0, wrap('x', div=False)))

print('# Generated by tools/htmlpurifier/gen-libxml-cases.py: `<libxml options>\\t<JSON HTML>`.')
for opt, html in cases:
    print('%d\t%s' % (opt, json.dumps(html, ensure_ascii=False)))
