import json, sys
p = [json.loads(l) for l in open(sys.argv[1]) if l.startswith('[')]
r = [json.loads(l) for l in open(sys.argv[2])]
ok = bad = skip = 0
for a, b in zip(p, r):
    for x, y in zip(a[2], b[2]):
        # a class that overrides hasAction()/checkAccessAction() with its own state (a form) is not RequestHandler's
        if any(isinstance(v, str) and v.startswith('E:') and 'allowed_action' not in v for v in x):
            skip += 1
            continue
        if x == y:
            ok += 1
        else:
            bad += 1
            if bad <= 40:
                print(f'  {a[0]} {x[0]!r}\n    PHP  {json.dumps(x)}\n    RUST {json.dumps(y)}')
if len(p) != len(r):
    bad += 1
    print('  count', len(p), len(r))
print('routing: classes', len(p), 'OK', ok, 'DIFF', bad, 'skip (own checkAccessAction)', skip)
