"""Compare v63r and v63s. Use a fixed DefId replacement per directory pair
in three compiler debug fields only, and compare both panels as bytes.
The viewer itself is the same checked-in JS in the two runs.
"""
from pathlib import Path
from collections import Counter
import os, sys, re, zlib, json, hashlib

base = Path(os.environ["RUNDIR"])/"big"
old,new=sys.argv[1:]
allowed={("audit","records","*","expansion","expansion"),("audit","records","*","evidence"),
         ("audit","unproved","*","question")}
change=re.compile(r"(?<= ~ user_code\[)[0-9a-f]{4}(?=\])")
def compare(a,b,keys=()):
    if a==b:
        return
    assert type(a)==type(b),(f,keys)
    if type(a) is dict:
        assert a.keys()==b.keys(),(f,keys)
        for k in a:
            compare(a[k],b[k],(*keys,k))
    elif type(a) is list:
        for x,y in zip(a,b,strict=True):
            compare(x,y,(*keys,"*"))
    else:
        if keys not in allowed or type(a) is not str or change.sub("xxxx",a)!=change.sub("xxxx",b):
            raise AssertionError((f,keys,str(a)[:200],str(b)[:200]))
        for x,y in zip(change.findall(a),change.findall(b),strict=True):
            if x!=y:
                pairs[x,y]+=1
        stats[keys]+=1

for group in ("examples-","","generated-"):
    before,after=base/(group+old),base/(group+new)
    files=lambda root:sorted(f.relative_to(root) for f in root.rglob("*.rs.z"))
    allfiles=files(before)
    assert allfiles and allfiles==files(after)
    stats=Counter()
    pairs=Counter()
    manifest=hashlib.sha256()
    differing=0
    for f in allfiles:
        a,b=[json.loads(zlib.decompress((root/f).read_bytes())) for root in (before,after)]
        for field in ("code_panel","timeline_panel"):
            assert a[field].encode()==b[field].encode(),(f,field)
            manifest.update(a[field].encode())
        compare(a,b)
        differing+=a!=b
        for ext in (".map",".rustc"):
            left,right=[(root/f).with_suffix(ext).read_bytes()for root in (before,after)]
            assert left==right,(f,ext,len(left),len(right))
            manifest.update(left)
    assert len(pairs)<=1
    print(group,old,new,len(allfiles),"audit changes",differing,manifest.hexdigest(),dict(pairs),dict(stats),flush=True)
