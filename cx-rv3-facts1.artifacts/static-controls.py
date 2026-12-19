"""Detach a static from each piece of its evidence, retaining the other pieces."""
from collections import Counter
import csv, hashlib, os, sys
from dataclasses import replace
from pathlib import Path
from types import SimpleNamespace

sys.path.insert(0, "scripts")
import rv3_readback as rb
from rv3_observe import Body, only, pointer_targets
from rv3_statics import statics

rd = Path(os.environ["RUNDIR"])
root = rd/"big"
rb.args = SimpleNamespace(view=root, work=root/'inspect', tests=Path('rustviz-plugin/tests'),
    combos=rd/'dirs/task/ref/combos/programs', generated=root/'generated', examples=root/'examples')
rb.driver = hashlib.sha256(Path("scripts/rv3_attachment_hir.rs").read_bytes()).digest()
rb.viewer = rb.digest(Path("rustviz-lib/src/helpers.js").read_bytes())
counts = Counter()


def verify(d, owner, key):
    raw = d.bodies[owner]
    def read():
        b = Body(d, raw, list(pointer_targets(d)))
        statics(b)
        return b

    b = read()
    i = only(b.defs[0])
    assert i is not None and b.reasons[i], (d.name,owner,b.conclusions)
    print(d.name,owner,b.conclusions,flush=True)
    counts["positive"]+=1

    def reject(container, field, new, why):
        old = container[field]
        assert old != new
        container[field] = new
        try:
            assert not read().conclusions, (d.name,owner,why)
            counts[why]+=1
        finally:
            container[field] = old

    for t in b.participants[0]:
        m = t.m
        if m.role not in ("dot","header"):
            continue
        assert m is d.marks[t.target]
        for prop,v in (("line", -1), ("end", -1), ("lane","765.1"),
                       ("column","wrong"), ("hit",None), ("binding",replace(key,body=-1)),
                       ("binding",replace(key,local=1)), ("handle","other"), ("symbols",("wrong",""))):
            reject(d.marks,t.target,replace(m,**{prop:v}),m.role+" "+prop)
        for style in (0,1):
            words = list(m.words)
            words[style] = words[style].replace(key.name,"WRONG")
            reject(d.marks,t.target,replace(m,words=words),m.role+" name "+str(style))
            words = list(m.words)
            if m.role=="header":
                words[style] = words[style].replace("immutable","mutable") if "immutable" in words[style] else words[style].replace("mutable","immutable")
            else:
                words[style] = words[style].replace(" holds "," held ")
            reject(d.marks,t.target,replace(m,words=words),m.role+" effect "+str(style))
        node = only(n for n in d.panel.iter() if n.get("data-rv-id")==m.id)
        assert node is not None
        for coord in (("x","y") if m.role=="header" else ("cx","cy")):
            reject(node.attrib,coord,str(int(node.attrib[coord])+500),coord)
        reject(node.attrib,"data-rv-var","elsewhere",m.role+" visible symbol")
        if m.role=="header":
            reject(d.tokens,m.handle,set(),"declaration token")
            reject(d.chosen,m.handle,replace(key,body=-1),"declaration binding")
    for other in d.static_decls.values():
        if other.name==key.name and key!=other:
            reject(d.static_decls,owner,other,"same name, different owner")
    item = raw["static_item"]
    reject(raw,"hidden_owner",True,"hidden")
    reject(raw,"kind","Const","const")
    reject(item,"mutable",not item["mutable"],"mutability")
    reject(item,"name",key.name+"_CHANGED","declared name")
    reject(item,"nested",True,"nested")
    reject(item["token"],"macros",["fake"],"expansion")
    reject(item["token"],"span",[0,0],"token span")
    reject(item["item"],"span",[0,0],"item span")
    reject(raw["source"],"line",100000,"declaration row")
    event = only(e for e in raw["events"] if e==b.events[i])
    reject(event,"type","Invented","place type")
    if event["k"]=="CallResult":
        reject(event,"callee","elsewhere::new","callee")
        reject(event,"successor",[0,911],"normal continuation")
    elif event.get("aggregate"):
        reject(event["aggregate"],"arity",900,"field count")
    elif event["constant"]:
        reject(event,"constant",False,"constant")
        if b.v[0]["ty"]=="&str":
            reject(d.hir,"literal",[],"literal span")
    assert read().reasons[i]


cache = root/sys.argv[1]
table = Path(sys.argv[2]) if len(sys.argv)>2 else Path(__file__).with_name("cp26-widths.tsv")
with table.open() as f:
    for row in csv.DictReader(f,delimiter="\t"):
        if not row["static declarations"]:
            continue
        d = rb.Drawing(cache,cache/(row['program']+".z"))
        assert len(d.static_decls)==len(row["static declarations"].split(", "))
        for owner,key in d.static_decls.items():
            verify(d,owner,key)
pos = counts.pop("positive")
print(pos,sum(counts.values()),dict(counts))
assert pos==41 and counts["same name, different owner"]==2
