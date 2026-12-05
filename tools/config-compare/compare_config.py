import json,sys
S=sys.argv[1]  # the folder with full_php.json and full_rust.json
p=json.load(open(S+'/full_php.json')); r=json.load(open(S+'/full_rust.json'))
print('classes', len(p['classes']), len(r['classes']), p['classes']==r['classes'])
if p['classes']!=r['classes']:
  print(' only php', [c for c in p['classes'] if c not in r['classes']][:10]); print(' only rust', [c for c in r['classes'] if c not in p['classes']][:10])
pc,rc=p['config'],r['config']
print('config', len(pc), len(rc), pc==rc)
n=0
for k in list(pc)+[k for k in rc if k not in pc]:
  if pc.get(k)!=rc.get(k):
    n+=1
    if n>40: continue
    if k in pc and k in rc and isinstance(pc[k],dict) and isinstance(rc[k],dict):
      for kk in list(pc[k])+[x for x in rc[k] if x not in pc[k]]:
        if pc[k].get(kk)!=rc[k].get(kk): print('DIFF',k,kk, json.dumps(pc[k].get(kk))[:200], '||', json.dumps(rc[k].get(kk))[:200])
    else: print('DIFF',k, json.dumps(pc.get(k))[:200],'||',json.dumps(rc.get(k))[:200])
print('diff classes', n)
bad=[k for k in p['probe'] if p['probe'][k]!=r['probe'].get(k)]
print('get() through middlewares: OK', len(p['probe'])-len(bad), 'DIFF', len(bad))
for k in bad[:10]: print('  ', k)
