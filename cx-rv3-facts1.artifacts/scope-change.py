"""Compare scope captions per compiler point, including moves between marks."""
from read import *
from collections import Counter,defaultdict
import re

def compare(old,next):
    src=Path(os.environ["B"])
    def subset(records):
        keys=defaultdict(list)
        for r in records:
            if r['fact']['kind'] not in ('Drop','StorageEnd'):continue
            k=(r['body'],r['witness'],r['fact']['kind'],r['fact'].get('place',{}).get('id',{}).get("local"))
            keys[k].append((r['mark'],r['explain']))
        return keys
    for f in files(next):
        x,y=[get(src/x/f.relative_to(src/next))['audit'] for x in [old,next]]
        a,b=[subset(j['records']) for j in (x,y)]
        for k in sorted(set(a)|set(b),key=str):
            if a[k]!=b[k]:
                oldlist=a[k] or [('--','--')];newlist=b[k] or [('--','--')]
                for m,n in zip(oldlist,newlist):
                    if m!=n:print(f.name[:-2],*k,*m,*n,sep='\t')
        if y["errors"]:print(f,"errors",str(y["errors"])[:81],file=sys.stderr)
if __name__=='__main__':compare(*sys.argv[1:])
