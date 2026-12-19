"""Make a compact blind reading sheet, no product obligations or witnesses.
Usage: python3 sample-read.py v14 cp23-sample.tsv >big/sample.jsonl
"""
from pathlib import Path
from types import SimpleNamespace
from concurrent.futures import ProcessPoolExecutor
import os,sys,hashlib,json
sys.path.insert(0,"scripts")
import rv3_readback as rb
from rv3_observe import Body,pointer_targets,only
from rv3_inventory import loc
rd=Path(os.environ["RUNDIR"])
root=rd/"big"
rb.args=SimpleNamespace(view=root,work=root/'inspect',tests=Path('rustviz-plugin/tests'),combos=rd/'dirs/task/ref/combos/programs',generated=root/'generated',examples=root/'examples')
rb.driver=hashlib.sha256(Path('scripts/rv3_attachment_hir.rs').read_bytes()).digest()
rb.viewer=rb.digest(Path('rustviz-lib/src/helpers.js').read_bytes())
cache=root/sys.argv[1]

def inspect(x):
    num,name,body,ix,ln,kind,_,category,local,*_=x.rstrip().split("\t")
    k,i,line,l=map(int,(body,ix,ln,local))
    d=rb.Drawing(cache,cache/(name+".z"))
    targets=list(pointer_targets(d))
    b=Body(d,d.bodies[k],targets)
    e=b.events
    current=e[i]
    assert kind==current["k"] and not b.rows[i]["rule"]
    lines=d.source.decode().splitlines()
    def place(p):
        if p is None:return "?"
        slot=p["local"]
        x="_"+str(slot)
        if slot<len(b.v) and b.root(slot):x+=":"+b.root(slot)
        for u in p["projection"]:
            if u=="deref":x="*"+x
            elif isinstance(u,dict)and "field" in u:x+="."+str(u["field"])
            elif isinstance(u,dict)and "downcast" in u:x+="/"+str(u["downcast"])
            else:x+=str(u)
        return x
    def desc(j):
        r=e[j]
        tags=[str(j),"bb%d[%d]"%tuple(r["at"]),r["k"],place(r["place"])]
        if r.get("op"):tags.append(r["op"])
        if "ordinal"in r:tags.append("@"+str(r["ordinal"]))
        if r.get("callee"):tags.append(r["callee"])
        if r.get("kind"):tags.append(r["kind"])
        if "copy_type"in r:tags.append("copy"if r["copy_type"]else "nonCopy")
        if r.get("store"):tags.append("into "+place(r["store"]))
        if r.get("input"):tags.append("from "+place(r["input"]))
        if r.get("aggregate"):tags.append(r["aggregate"].get("name") or r["aggregate"]["kind"])
        if "loan"in r:tags.append("loan "+str(r["loan"]))
        if r.get("region")is not None:tags.append("R"+str(r["region"]))
        if r.get("constant"):tags.append("constant")
        if r.get("successor"):tags.append("to "+loc(r["successor"]))
        if r.get("k")=="DropSite":
            runs=[loc(q["runtime"])+" "+place(q["place"]) for q in b.raw["runtime"]if q["at"]==r["at"]and not q["cleanup"]]
            tags.extend(["live="+str(r["drop_live"]),"runtime="+(",".join(runs)or "none")])
        if j!=i and b.rows[j]["rule"]:tags.append(b.rows[j]["rule"])
        return " ".join(tags)
    points={tuple(current["at"])}
    if kind in {"Activation","LoanEnd"}:
        points.add(tuple(current["issue"] if current["loan"] is None else b.raw["loans"][current["loan"]]["at"]))
    def associated(j):
        r=e[j]
        if tuple(r["at"])in points:return True
        return l<len(b.v) and b.scratch(l) and r["place"]["local"]==l and b.rows[j]["lane"]=="normal"
    relevant=[j for j in range(len(e))if associated(j)]
    neighbors=[j for j in range(len(e)) if b.rows[j]["line"]==line and b.rows[j]["lane"]=="normal"and not b.rows[j]["rule"]]
    allrows=sorted({line,*[b.rows[j]["line"] for j in relevant]})
    marks=[]
    for t in targets:
        m=t.m
        if not os.getenv("ALL_TARGETS") and m.role in ("header","bracket","line","branch_line","closure_frame","branch"):continue
        same=m.binding and m.binding.body==k and m.binding.local==l
        if m.line not in allrows and abs(m.line-line)>1 and not same and not any(owner==k and lo<=m.line<=hi for _,_,lo,hi,owner in d.hir["body"]):continue
        marks.append(dict(target=t.target,id=m.id,line=m.line,role=m.role,column=m.column,lane=m.lane,
                          on_slot=bool(same),words=m.words,hit=m.hit))
    v=b.v[l] if l<len(b.v)else {}
    return dict(num=num,name=name,body=k,index=i,line=line,kind=kind,group=category,
        raw=current,related=[desc(j)for j in relevant if j!=i],
        neighbors=[desc(j)for j in neighbors if j not in relevant],
        description=desc(i),site=b.site(i),source=lines[line-1].strip(),span=" ".join(b.source(i).split())[:250],
        subject=place(current["place"]),ty=v.get("ty"),marks=marks)

if __name__=='__main__':
    with ProcessPoolExecutor(4)as p:
        for rec in p.map(inspect,Path(sys.argv[2]).read_text().splitlines()):
            print(json.dumps(rec,ensure_ascii=False))
