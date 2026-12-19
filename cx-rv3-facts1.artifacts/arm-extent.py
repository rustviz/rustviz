"""Find possible assignments or calls after a selected arm. Audit
witnesses guide the search only. Confirm with MIR and call sites."""
from observe_case import *
from read import files,get
from rv3_inventory import loc
from concurrent.futures import ProcessPoolExecutor
import re,json

def entries(job):
    tag,f=job
    doc=get(f)
    d=None
    lines=[]
    for r in doc.get("audit",{}).get("records",[]):
        c=r.get("cue")
        if not isinstance(c,dict) or not (q:=c.get("SourceArm")):continue
        if d is None:d=rb.Drawing(base/tag,f)
        owner=r["body"]
        w=r["witness"]
        if not (p:=re.search(r"bb(\d+)\[(\d+)\]",w)):continue
        site=d.bodies[owner]["sites"][loc(tuple(map(int,p.groups())))]
        x,y=site["callsite"]
        leg=d.legs.get((owner,f"{q['branch']}.{q['arm']}"))
        where=("unknown" if not leg else
               "inside" if (leg[0]<=x<y<=leg[1] or leg[8]<=x<y<=leg[9]) else
               "later" if x>=leg[5] and x<y else "other")
        lines.append([where,tag,d.name,str(owner),r["mark"],r["fact"]["kind"],q["label"],q["anchor"],p[0],
                      str(site["line"]),str(leg and (leg[2],leg[3])),r["explain"]])
    return lines

if __name__=="__main__":
    tag=sys.argv[1]
    jobs=[(v,f) for v in (tag,"examples-"+tag,"generated-"+tag) for f in files(v)]
    seen=Counter()
    with ProcessPoolExecutor(3) as pool:
        for lines in pool.map(entries,jobs,chunksize=6):
            for row in lines:
                print("\t".join(row))
                seen[row[0]]+=1
    print(len(jobs),seen,file=sys.stderr)
