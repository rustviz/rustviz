from pathlib import Path
from collections import Counter
import zlib,os,json,sys,re
B=Path(os.environ['B'])
old=B/sys.argv[1]
new=B/sys.argv[2]
stats=Counter()
traces=Counter()
cases={}
def read(f):return json.loads(zlib.decompress(f.read_bytes()))
def delta(x,y,k):
    if x==y:return
    if isinstance(x,dict) and isinstance(y,dict):
        for fld in sorted(set(x)|set(y)):
            delta(x.get(fld),y.get(fld),k+(fld,))
    elif isinstance(x,list) and isinstance(y,list) and len(x)==len(y):
        for m,n in zip(x,y):
            delta(m,n,k+('*',))
    else:
        assert k in (("audit","records","*","evidence"),("audit","unproved","*","question")), (f,k)
        assert type(x) is type(y) is str
        assert re.sub(r"user_code\[[0-9a-f]{4}\]", "user_code[ID]", x)==re.sub(r"user_code\[[0-9a-f]{4}\]", "user_code[ID]", y), (f,x,y)
        stats[k]+=1
        traces[str(f),k]+=1
        if k not in cases:
            cases[k]=1
            print(f,k,str(x)[:252],str(y)[:252])
for p in sorted(new.rglob("*.rs.z")):
    f=p.relative_to(new)
    delta(read(old/f),read(p),())
print(stats)
print(Counter(k for file,k in traces))
print("changed figures",len(set(f for f,k in traces)), "all leaves differ only in displayed user_code crate ID")
