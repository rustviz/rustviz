"""Compare every text on the two frozen renders of the pointer comparison change.

Cross-check each changed arrow or function text against independently
observed native occurrences. No product proof or carrier map is read.
"""
from observe_case import base, rb, Body, pointer_targets, only
from read import files, get
from rv3_pointers import pointers
from collections import Counter
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import csv,json,multiprocessing,os,sys


def measure(job):
    old,new,name=job
    a,b=[get(base/tag/name) for tag in [old,new]]
    if a["timeline_panel"]==b["timeline_panel"] and a["code_panel"]==b["code_panel"]:
        return old,False,[]
    assert a["code_panel"]==b["code_panel"],(old,name)
    x,y=[rb.Drawing(base/tag,base/tag/name) for tag in [old,new]]
    assert x.name==y.name and x.source==y.source and x.bodies==y.bodies
    links={}
    targets=list(pointer_targets(y))
    for owner,raw in y.bodies.items():
        body=Body(y,raw,targets)
        pointers(body)
        for occurrences,citations,reason in body.conclusions:
            placement=only({ref[0] for ref in citations})
            assert placement is not None
            native=[]
            for n in occurrences:
                r=body.events[n]
                native.append([n,r["k"],r["place"],r["at"],r.get("successor"),
                               r.get("loan"),r.get("kind"),r.get("input"),r.get("ordinal")])
            links.setdefault(placement,[]).append((owner,reason,citations,native))
    rows=[]
    for n,(p,q) in enumerate(zip(x.marks,y.marks,strict=True)):
        assert (p.id,p.column,p.line,p.lane,p.role,p.endpoints,p.symbols)==(
            q.id,q.column,q.line,q.lane,q.role,q.endpoints,q.symbols),(x.name,p,q)
        if p.words==q.words:
            continue
        assert p.hit and q.hit and q.role in ("arrow","dot","call") and n in links,(x.name,n,p,q)
        facts=links.pop(n)
        owner=only({f[0] for f in facts})
        assert owner is not None
        reason=" + ".join(f[1] for f in facts)
        evidence=json.dumps([f[2:] for f in facts],ensure_ascii=False,separators=(',',':'))
        rows.append([old,new,x.name,owner,q.line,n,q.id,q.lane,*q.hit,
                     reason,evidence,*p.words,*q.words])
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
