"""Inventory the MIR consumers of otherwise unnamed transfers from captures.
Diagnostic selection from the old build only. Not used as a coverage rule.
"""
from collections import Counter
import csv
import re
from observe_case import *
from read import get,files
from rv3_arguments import sole
from rv3_calls import call

out = csv.writer(sys.stdout, delimiter="\t", lineterminator="\n")
out.writerow("suite file body mark id kind subject read staged destination call argument callee callee_span change before".split())
counts=Counter()
for prefix in ("","generated-","examples-"):
    tag=prefix+sys.argv[1]
    for f in files(tag):
        counts["files"]+=1
        obj=get(f)
        rows=[r for r in obj["audit"]["records"] if r.get("capture") and
              r["fact"]["kind"] in ("Move","Copy") and r["fact"].get("to")=="Unspecified"]
        if not rows: continue
        d=rb.Drawing(base/tag,f)
        ts=list(pointer_targets(d))
        bodies={}
        for r in rows:
            if r["body"] not in bodies:
                bodies[r["body"]]=Body(d,d.bodies[r["body"]],ts)
            b=bodies[r["body"]]
            q=r["fact"]
            source=q["source"]
            loc=re.fullmatch(r"Point\(At\(bb(\d+)\[(\d+)\]\)\)",r["witness"])
            n=s=j=k=None
            callee=site=reason=slot="-"
            if loc:
                pt=list(map(int,loc.groups()))
                n=only(b.peers(pt,q["kind"],source["id"]))
                if n is not None:
                    s=only(b.peers(pt,"Assignment"))
            if s is not None:
                j=sole(b,s)
                reason=b.events[s].get("op")
            if j is not None:
                v=b.events[j]
                k=only(b.peers(v["at"],"CallResult"))
                reason=v["k"]+"/"+str(v.get("op"))
            if k is not None:
                t=b.events[k]
                slot=v.get("ordinal")
                callee=t["callee"]
                site=b.source(k)[:100]
                c=call(b,k)
                if c and j in c.args.values():
                    reason=("exact" if c.written and c.target()==c.function else "other call")
            counts[(q["kind"],reason,callee if reason=="exact" else "")]+=1
            out.writerow([prefix or "normal",str(f.relative_to(base/tag))[:-2],b.body,r["mark"],r["id"],
                q["kind"],source["name"],n,s,j,k,slot,callee,site,reason,r["explain"]])
print(counts,file=sys.stderr)
