"""Diagnose staged assignments by walking forward on the compiler export.
Use audit records for candidate selection only. No coverage credit."""
from observe_case import *
from read import get, files
from collections import deque
import csv, re


def bypass(b, start, goal):
    todo=deque([(tuple(start), [])])
    seen=set()
    while todo:
        (k,n),route=todo.popleft()
        if [k,n]==goal or (k,n) in seen:
            continue
        seen.add((k,n))
        bb=b.blocks[k]
        if not bb["real"] or bb["cleanup"]:continue
        if [k,n]!=bb["end"]:
            todo.append(((k,n+1),route))
        else:
            path=route+[k]
            nexts=[to for to in bb["targets"] if b.blocks[to[0]]["real"]
                   and not b.blocks[to[0]]["cleanup"] and to[0] not in bb.get("invalid",())]
            if not nexts:return "exit:"+".".join(map(str,path))
            for dest in nexts:
                if dest[0] in path and not (dest[0]==k==goal[0] and n<goal[1]):
                    return "cycle:"+".".join(map(str,path+[dest[0]]))
                todo.append((tuple(dest),path))
    return "forced"


def at(s):
    return list(map(int,re.fullmatch(r"bb(\d+)\[(\d+)\]",s).groups()))


out=csv.writer(sys.stdout,delimiter="\t",lineterminator="\n")
out.writerow("suite file body element origin mode kind words cut route bypass Explain Brief".split())
for pre in ("","examples-","generated-"):
    tag=pre+sys.argv[1]
    for f in files(tag):
        counts["files"]+=1
        data=get(f)
        rows=[(r,x) for r in data["audit"]["records"] if (x:=r["fact"].get("delivery"))
              and x.get("extracted") and (x["source_side"] or x["receipt"])]
        if not rows:continue
        d=rb.Drawing(base/tag, f)
        bodies={}
        for r,x in rows:
            n=r["body"]
            if n not in bodies:bodies[n]=Body(d,d.bodies[n],[])
            b=bodies[n]
            read=at(x["read"])
            dest=at(r["route"][-1])
            path=bypass(b,read,dest)
            name=next(iter(x["origin"])) if isinstance(x["origin"],dict) else x["origin"]
            variant=("assignment" if "uses that value" in r["explain"] else
                     "binding" if "If Rust binds" in r["explain"] else "other")
            key=(name,x["mode"],variant,path.split(":")[0])
            counts[key]+=1
            out.writerow([pre or "normal",str(f.relative_to(base/tag))[:-2],n,r["mark"],name,x["mode"],
                          "receipt" if x["receipt"] else "source",variant,x["read"],",".join(r["route"]),
                          path,r["explain"],r["brief"]])
print(counts, file=sys.stderr)
