import json, sys
NAMES = ['url', 'is_absolute_url', 'is_relative_url', 'is_root_relative_url', 'is_site_url', 'absoluteURL', 'absoluteURL ROOT', 'makeRelative',
         'normaliseTrailingSlash', 'join_links(admin/pages, u)', 'join_links(u, edit?x=2)', 'parse_url', 'getURL', 'getURL(true)', 'getExtension', 'remaining', 'isMedia', 'match', 'HTTPRequestBuilder', 'Director rules']
p = [json.loads(l) for l in open(sys.argv[1])]
r = [json.loads(l) for l in open(sys.argv[2])]
ok = bad = 0
for a, b in zip(p, r):
    if a == b:
        ok += 1
        continue
    bad += 1
    if isinstance(a, dict):
        print('  globals PHP ', a, '\n          RUST', b)
        continue
    for i, (x, y) in enumerate(zip(a, b)):
        if x != y:
            if NAMES[i] == 'match':
                for j, (mx, my) in enumerate(zip(x, y)):
                    if mx != my:
                        print(f'  {a[0]!r} match#{j}: PHP {json.dumps(mx)}\n{" "*len(repr(a[0]))}            RUST {json.dumps(my)}')
            else:
                print(f'  {a[0]!r} {NAMES[i]}: PHP {json.dumps(x)} RUST {json.dumps(y)}')
if len(p) != len(r):
    bad += 1
    print('  count', len(p), len(r))
print('control: OK', ok, 'DIFF', bad)
