"""Byte-compare whole render captures, inventory and fact map before/after caching."""
import sys,os,zlib,hashlib,json
from pathlib import Path
from collections import Counter

B=Path(os.environ['RUNDIR'])/'big'
old,new=sys.argv[1:3]
fail=Counter()
for pre in ['', 'examples-','generated-','off-','off-examples-','off-generated-']:
    oldset,newset=[B/(pre+name) for name in (old,new)]
    n=0
    paths={p.relative_to(oldset) for p in oldset.rglob('*') if p.is_file()}
    assert paths and paths=={p.relative_to(newset) for p in newset.rglob('*') if p.is_file()},(oldset,newset)
    manifest=hashlib.sha256()
    for path in sorted(paths):
        x,y=[(base/path).read_bytes() for base in [oldset,newset]]
        manifest.update(str(path).encode()+b'\x00'+hashlib.sha256(x).digest())
        if path.suffix=='.z':
            n+=1
        if x==y:
            continue
        what=path.suffix
        if what=='.z':
            a,b=[json.loads(zlib.decompress(data)) for data in (x,y)]
            what=','.join(k for k in sorted(set(a)|set(b)) if a.get(k)!=b.get(k)) or 'encoding'
        fail[pre,what]+=1
        print('difference',pre,path,what)
    print('checked',pre+'*',n,len(paths),manifest.hexdigest(),flush=True)
print('changed',dict(fail))
if fail:sys.exit(1)
