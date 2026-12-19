"""Compare panels unconditionally, then report raw and crate-id-only differences.

The installation path contributes to rustc's crate disambiguator. Determine
both ids from the same function on both builds. Allow their direct substitution
only in rustc debug names in audit records. Never touch a rendered panel.
"""
from read import *
import re, hashlib
B=Path(os.environ["RUNDIR"])/"big"
def crate(tag):
    a=get(B/tag/"tuple_field_write.rs.z")["audit"]
    names=set(re.findall(r"user_code\[[0-9a-f]+\]",str(a)))
    if len(names)!=1:
        raise ValueError((tag,names))
    return names.pop().encode()
tags=sys.argv[1:3]
old,new=map(crate,tags)
print("crate identifiers",old,new)
failures=collections.Counter()
def changed(name,x,y):
    if x==y:return
    failures[name]+=1
    if failures[name]<=5:print("changed",path,name)
for prefix in (sys.argv[3:] or ['', 'examples-', 'generated-', 'off-', 'off-examples-', 'off-generated-']):
    prefix=prefix.replace('normal','')
    left,right=(B/(prefix+tag)for tag in tags)
    paths={p.relative_to(left) for p in left.rglob('*') if p.is_file()}
    assert paths and paths=={p.relative_to(right)for p in right.rglob('*')if p.is_file()}
    count=collections.Counter()
    manifest=hashlib.sha256()
    for path in sorted(paths):
        x,y=((r/path).read_bytes() for r in (left,right))
        count[path.suffix]+=1
        if x==y:
            count["identical "+path.suffix]+=1
            continue
        if path.suffix!=".z" or prefix.startswith("off-"):
            changed(path.suffix,x,y)
            continue
        unzipped=[zlib.decompress(z)for z in (x,y)]
        a,b=map(json.loads,unzipped)
        # Even an unanticipated non-panel change must fail here.
        aa,bb=a.pop("audit"),b.pop("audit")
        changed("render",a,b)
        changed("raw",unzipped[0].replace(old,new),unzipped[1])
        if aa!=bb:
            count["audit differs"]+=1
            for k in set(aa)|set(bb):
                if aa.get(k)!=bb.get(k):count["audit "+k]+=1
        manifest.update(str(path).encode()+b'\0'+hashlib.sha256(x).digest())
    print(prefix+'*',dict(count),manifest.hexdigest(),flush=True)
print("failures",dict(failures))
sys.exit(bool(failures))
