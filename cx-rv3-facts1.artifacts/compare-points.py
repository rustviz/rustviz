from read import *
import re
from collections import Counter
B=Path(os.environ["B"])
old,new,tag=sys.argv[1:]
seen=set()
for n,s,*_ in map(json.loads,(B/(tag+'-witness.jsonl')).open()):
 if s=='-':seen.add(n)
def counts(d,n):
    dirs=[d,'examples-'+d,'generated-'+d]
    a,=[get(p)['audit']for folder in dirs if (p:=B/folder/(n+'.z')).exists()]
    c=Counter()
    for r in a['records']:
        f=r['fact']
        k=f['kind']
        if k=='CopyBehavior':
            c[r['body'],k,f['copy'],f['ty']]+=1
        elif k=='StorageEnd':
            for pt in re.findall(r'Point\(At\(bb[0-9]+\[[0-9]+\]\)\)',r['witness']):
                c[r['body'],k,r['mark'],str(f['place']['id']),pt]+=1
    return c
c=Counter()
for n in sorted(seen):
    a,b=counts(old,n),counts(new,n)
    for p,j in (a-b).items():
        c[p[1]]+=j
        print(n,*p,j)
print(len(seen),c,file=sys.stderr)
