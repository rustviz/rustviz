#!/usr/bin/env python3
"""Compare panels, metadata and independent exports. Keep non-rendering diagnostics separate."""
import collections,hashlib,json,os,pathlib,sys,zlib
P=pathlib.Path
B=P(os.environ['RUNDIR'])/"big"
old,new=sys.argv[1:3]
bad=0
def compare(prefix, hit):
    def folder(tag):
        return B/(("hit-" if hit else "")+prefix+tag)
    a,b=folder(old),folder(new)
    def files(d):
        return {p.relative_to(d) for p in d.glob("**/*.rs.z")}
    fs=files(a)
    assert fs and fs==files(b),(a,b,len(fs),len(files(b)),sorted(fs ^ files(b))[:3])
    def load(d):
        return zlib.decompress(d.read_bytes())
    def digest(s):
        return hashlib.sha256(s).hexdigest()[:16]
    count=collections.Counter()
    changed=0
    def check(name,aa,bb):
        nonlocal changed
        assert type(aa)==type(bb),(type(aa),type(bb),name,p)
        count[name]+=1
        if aa==bb:
            return
        changed+=1
        count["changed."+name]+=1
        x,y=(z if type(z)==bytes else str(z).encode() for z in [aa,bb])
        print("DIFF",b.name,p,name,digest(x),digest(y),sep="\t")
    for p in sorted(fs):
        if hit:
            check("hit",load(a/p),load(b/p))
            continue
        doc,other=map(lambda f:json.loads(load(f/p)),[a,b])
        assert doc.keys()==other.keys(),(p,doc.keys(),other.keys())
        if 'error' in doc:
            assert prefix=="off-" and str(p) in {"shapes/cr_p06_async.rs.z","shapes/cr_p09_user_macro.rs.z"}
            assert doc["error"]==101 and doc["stderr"].startswith("error: rustviz: unsupported:")
            check("diagnostic.code",doc["error"],other["error"])
            check("diagnostic.stderr",doc["stderr"],other["stderr"])
            print("error",p,doc["error"],"diagnostic bytes",doc["stderr"]==other["stderr"])
            continue
        assert doc["timeline_panel"] and doc["code_panel"]
        for k in sorted(doc):
            check(k,doc[k],other[k])
        if not prefix.startswith("off-"):
            check("rustc",load((a/p).with_suffix(".rustc")),load((b/p).with_suffix(".rustc")))
            check("map",(a/p).with_suffix(".map").read_bytes(),(b/p).with_suffix(".map").read_bytes())
    print(a.name,b.name,len(fs),dict(count),"changed",changed,flush=True)
    return changed
for prefix in sys.argv[3:] or ["normal","generated-","examples-","off-","off-examples-","off-generated-"]:
    if prefix=="normal":prefix=""
    bad+=compare(prefix,False)
    if not prefix.startswith("off-"):
        bad+=compare(prefix,True)
assert not bad,bad
