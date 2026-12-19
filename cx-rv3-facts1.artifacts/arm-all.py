"""Locate arm claims for investigation. No product data feeds the verdict."""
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
        if not (hit:=re.search(r"(?i)\bin the (.*?) arm, ",r.get("label") or "")):continue
        if d is None:d=rb.Drawing(base/tag,f)
        owner=r["body"]
        w=r["witness"]
        if not (p:=re.search(r"bb(\d+)\[(\d+)\]",w)):continue
        site=d.bodies[owner]["sites"][loc(tuple(map(int,p.groups())))]
        x,y=site["callsite"]
        spans=[]
        test=next(iter(re.findall(r"bb(\d+)\[(\d+)\]",r["arm"] or "")),None)
        if test:
            a,z=d.bodies[owner]["sites"][loc(tuple(map(int,test)))]["callsite"]
            for (b,k),leg in d.legs.items():
                if b==owner and leg[4]<=a<z<=leg[5] and (leg[12]!="match" or z<=leg[8]):
                    spans.append((leg,k,d.source[leg[8]:leg[9]].decode().replace("\n"," ")[:32]))
        which=[(leg,k,src) for leg,k,src in spans if leg[12]=="match"] or spans
        where=("unknown" if not spans else "different" if not which else
               "inside" if any(leg[0]<=x<y<=leg[1] or leg[8]<=x<y<=leg[9] for leg,k,_ in which) else
               "later" if any(x>=leg[5] and x<y for leg,k,_ in which) else "other")
        lines.append([where,tag,d.name,str(owner),r["mark"],r["fact"]["kind"],hit[1],next(iter(c),"") if isinstance(c,dict) else str(c),p[0],
                      str(site["line"]),str([leg[12]+":"+k for leg,k,_ in which]),str(r.get("departure")),r["explain"].replace("\n"," ")])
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
