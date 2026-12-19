"""Independently damage the iterator chain or its displayed loan."""
from observe_case import *
from rv3_receiver_reads import compact_iterator,inspect
from links.svg_replays import words,structural
from read import get
from xml.sax.saxutils import escape
import html,re,shutil,tempfile,zlib,json,subprocess

case=base/sys.argv[1]
path=Path("generated/iterator_result.rs.z")
rb.args.examples=Path(__file__).parent/"pass-extra"
d=rb.Drawing(case,case/path)
def check(d):
    d.departures={}
    b=Body(d,d.bodies[3],list(pointer_targets(d)))
    return b,list(compact_iterator(b))
b,[(t,owner,ids)]=check(d)
assert ids==[90,95,96,2,98,99,97,105,104]
m=d.marks[t]
print("original",m.id,m.words)
def edit(q,k,val,reason):
    old=q[k]
    assert old!=val
    q[k]=val
    try:
        reread,proofs=check(d)
        assert not proofs,(reason,val,proofs)
        counts[reason]+=1
    finally:
        q[k]=old

for i,k,x in [
        (90,"type","std::vec::IntoIter<String>"),(95,"kind","Shared"),
        (96,"auto_ref",False),(2,"place",dict(local=26,projection=[])),
        (98,"ordinal",2),(99,"successor",[0,0]),(105,"copy_type",True),
        (104,"place",dict(local=0,projection=[]))]:
    row,=[e for e in b.raw["events"] if e==b.events[i]]
    edit(row,k,x,k)
edit(b.blocks[23],"lang","Other","lang")
edit(b.blocks[23],"call_source","Other","source")
edit(b.raw["loans"][5],"activate",[0,0],"activation")
edit(b.site(95),"span",[0,0],"reservation extent")
edit(b.blocks[24]["arguments"][0],"span",[0,0],"operand extent")
edit(b.v[26],"ty","&std::string::String","mutability")
edit(b.v[26],"immutable_ref",True,"reference kind")
edit(b.v[26],"copy_type",True,"Copy")
edit(only(e for e in b.raw["events"] if e==b.events[104]),"type","&'?27 std::string::String","return type")
edit(b.v[29],"ty","std::vec::IntoIter<String>","type")
print("compiler edits",sum(counts.values()),dict(counts))

with tempfile.TemporaryDirectory(dir=base) as folder:
    tmp=Path(folder)
    raw=get(case/path)
    svg=raw["timeline_panel"]
    key="(?:"+"|".join(map(re.escape,{m.id,escape(m.id)}))+")"
    node=re.compile(r'<[^<>]*\bdata-rv-id="'+key+r'"[^<>]*>')
    part,=node.findall(svg)
    jobs=[]
    def challenge(label,fn=None):
        panel=svg
        if fn:
            changed=fn(part)
            assert changed!=part,(label,part)
            panel=node.sub(lambda m:changed,svg)
        root=tmp/"in"/str(len(jobs))
        f=root/path
        f.parent.mkdir(parents=True)
        f.write_bytes(zlib.compress(json.dumps(dict(code_panel=raw["code_panel"],timeline_panel=panel)).encode()))
        shutil.copyfile((case/path).with_suffix(".rustc"),f.with_suffix(".rustc"))
        jobs.append((label,root,f))
    challenge("positive")
    for a,z in [("Some","None"),("is true","is false"),("next borrows","iter_mut borrows"),
                ("IterMut","Iter"),("mutably until returning","immutably until returning"),
                ("until returning","until unwrap returns"),("Move next","Copy next"),
                ("into unwrap","into next"),("for m’s","for v2’s"),("mutable reference","immutable reference")]:
        for k in (0,1):
            challenge(f"words {k}",words(k,escape(html.escape(a)),escape(html.escape(z))))
    for label in ("row","role","lane","source","destination","hidden"):
        challenge(label,structural(label))
    subprocess.run(["node","scripts/rv3_hovers.mjs","rustviz-lib/src/helpers.js",tmp/"in",tmp/"view"],check=True)
    rb.args.view=tmp/"view"
    for f in list(rb.args.view.iterdir()):
        f.rename(f.with_name("hit-"+f.name))
    errors=[]
    for label,root,f in jobs:
        raw=rb.Drawing(root,f)
        _,proof=check(raw)
        inspect(raw)
        if label=="positive":
            assert proof==[(t,owner,ids)] and not raw.issues
        elif proof or (label!="hidden" and not raw.issues):
            errors.append((label,proof,raw.issues))
    print("SVG tests",dict(Counter(label for label,*_ in jobs)),"errors",errors[:1])
    assert not errors
