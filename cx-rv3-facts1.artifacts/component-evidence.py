"""Pair every changed text with the native events behind the transfer
or with the proper spelling in HIR. The old render must fail the new
spelling check for each capitalized qualified path.
"""
from observe_case import base, rb, Body, pointer_targets, only
from read import files, get
from rv3_components import components
from rv3_receivers import receivers
from collections import Counter
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import csv,json,multiprocessing,os,sys,re


def measure(job):
    old,new,name=job
    a,b=[get(base/tag/name) for tag in [old,new]]
    if a["timeline_panel"]==b["timeline_panel"] and a["code_panel"]==b["code_panel"]:
        return old,False,[]
    assert a["code_panel"]==b["code_panel"],(old,name)
    x,y=[rb.Drawing(base/tag,base/tag/name) for tag in [old,new]]
    assert x.name==y.name and x.source==y.source and x.bodies==y.bodies
    x.check_call_spelling()
    y.check_call_spelling()
    assert not y.issues,(x.name,y.issues[:2])
    links={}
    targets=list(pointer_targets(y))
    for owner,raw in y.bodies.items():
        body=Body(y,raw,targets)
        components(body)
        prior=len(body.conclusions)
        receivers(body)
        for k,(occurrences,citations,reason) in enumerate(body.conclusions):
            if k>=prior and reason not in ("method borrows a preceding result until return",
                                           "iterator borrowed by next before named receipt"):
                continue
            placement=only(citations)
            assert placement and placement[0] not in links
            native=[]
            for n in (*occurrences,*body.placements[k]["via"]):
                r=body.events[n]
                native.append([n,r["k"],r["place"],r["at"],r.get("successor"),
                               r.get("ordinal"),r.get("move_out"),r.get("callee"),r.get("aggregate")])
            links[placement[0]]=(owner,reason,native)
    rows=[]
    for n,(p,q) in enumerate(zip(x.marks,y.marks,strict=True)):
        assert (p.id,p.column,p.line,p.lane,p.role,p.endpoints,p.symbols)==(
            q.id,q.column,q.line,q.lane,q.role,q.endpoints,q.symbols),(x.name,p,q)
        if p.words==q.words:
            continue
        order=[]
        names={}
        corrected=list(p.words)
        for issue in x.issues:
            if issue["mark"]!=p.id or issue["words"]!=p.words:
                continue
            s,j=issue["why"]
            i=issue["style"]
            corrected[i]=corrected[i].replace(s,j)
            sites=[v for v in y.hir["application"] if y.source[v[6]:v[7]].decode()==j]
            if not sites:
                sites=[(k,z["end"],z["callee"])for k,raw in y.bodies.items()for z in raw["blocks"]
                       if z.get("lang") and z["callee"].endswith("::"+j)]
            assert sites,(x.name,issue)
            names[j]=sites
        if n in links:
            assert p.hit and q.hit and q.role in ("fn","arrow")
            owner,reason,evidence=links.pop(n)
            order.extend(evidence)
        else:
            assert p.hit==q.hit and names and corrected==q.words,(x.name,n,p,q,corrected)
            owner=""
            reason="qualified call spelling"
        if names:
            order.append(names)
        rows.append([old,new,x.name,owner,q.line,n,q.id,q.lane,*(q.hit or ["",""]),
                     reason,json.dumps(order,ensure_ascii=False,separators=(',',':')),
                     *p.words,*q.words])
    assert not links and rows,(x.name,links,len(rows))
    return old,True,rows
if __name__=="__main__":
    out,old,new=sys.argv[1:]
    jobs=[]
    for prefix in ("","examples-","generated-"):
        a,b=prefix+old,prefix+new
        names=[f.relative_to(base/a) for f in files(a)]
        assert names and names==[f.relative_to(base/b) for f in files(b)]
        jobs.extend((a,b,name)for name in names)
    counts=Counter()
    with Path(out).open("w") as f,ProcessPoolExecutor(
            int(os.getenv("JOBS",4)),mp_context=multiprocessing.get_context("fork")) as pool:
        w=csv.writer(f,delimiter="\t",lineterminator="\n")
        w.writerow(["old","new","file","body","line","target","id","lane","x","y",
                    "reason","events","old Explain","old Brief","Explain","Brief"])
        for tag,changed,rows in pool.map(measure,jobs,chunksize=5):
            counts[tag,"figures"]+=1
            counts[tag,"changed"]+=int(changed)
            counts[tag,"marks"]+=len(rows)
            for row in rows:
                counts[tag,row[10]]+=1
                w.writerow(row)
    for key,n in sorted(counts.items()):
        print(*key,n)
