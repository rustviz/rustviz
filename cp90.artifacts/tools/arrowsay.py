"""arrowsay.py DIR...: arrows whose kind and first claim don't fit."""
import json,sys,re
from pathlib import Path
from collections import Counter,defaultdict
C=Counter();E=defaultdict(list)
for D in sys.argv[1:]:
  for d in sorted(Path(D).iterdir()):
    try: p=json.load(open(d/'page.json'))
    except Exception: continue
    src=(d/'src/lib.rs').read_text().split('\n')
    for k,c in p['claims'].items():
        m=re.search(r'^(.*)@L(\d+)[-\d]*:arrow:(\w+)',k)
        if not m: continue
        def kinds(x):
            x=x['claim'] if 'claim' in x else x
            if isinstance(x,str): return x
            a=next(iter(x)); return kinds(x[a]) if a=='May' or a=='FromLine' else a
        ks='+'.join(kinds(x) for x in c[:1]) or 'none'
        C[(m[3],ks)]+=1; E[(m[3],ks)].append((d.name,k,src[int(m[2])-1].strip()[:80]))
for k,n in C.most_common():
    print(n,*k)
    if n<60:
        for e in E[k][::max(1,n//3)][:3]: print('      ',*e)
