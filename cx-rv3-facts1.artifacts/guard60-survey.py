"""Enumerate MIR RefForGuard stores, HIR arm owners and reached captions.
Collect all candidates at the pattern and guard rows (including missed
targets) before deciding any is a match. No producer metadata is read."""
from observe_case import rb,base,Body,pointer_targets,only
from rv3_paths import written_row
from rv3_borrows import issued
from pathlib import Path
from collections import Counter
from concurrent.futures import ProcessPoolExecutor
import zlib,os,json,sys,re

count=Counter()
expr=re.compile(r"\bguard(?:’s)? (?:immutable borrow|borrows)|\binside the guard\b",re.I)
def scan(item):
    v,name=item
    root=base/v
    path=root/name
    data=zlib.decompress(path.with_suffix(".rustc").read_bytes())
    if b'"guard_ref":true' not in data:
        return []
    d=rb.Drawing(root,path)
    ts=list(pointer_targets(d))
    result=[]
    for h,raw in d.bodies.items():
        b=Body(d,raw,ts)
        for i in b.kind["GuardView"]:
            e=b.events[i]
            l=e["place"]["local"]
            a,z=b.site(i)["span"]
            g=only(t for t in d.hir["guard"] if t[4]==b.owner and t[7]<=a<z<=t[8])
            m=only(j for j in b.peers(e["at"],"Borrow") if b.events[j]["store"]==e["place"])
            row=written_row(b,i)
            lane=f"{g[5]}.{g[6]}" if g else None
            source=b.events[m]["place"] if m is not None else {}
            lender=source.get("local")
            target=b.root(lender) if lender is not None else None
            useful=[]
            for j,t in enumerate(d.marks):
                if (t.role not in ("dot","call","arrow","fn") or t.line!=row and
                   not (g and g[9]<=t.line<=g[3] and any(expr.search(w) for w in t.words))):
                    continue
                if t.binding and t.binding.body!=h:continue
                if (t.binding and t.binding.local==lender or any(expr.search(w) for w in t.words)):
                    useful.append([j,t.role,t.line,t.lane,t.column,t.binding.local if t.binding else None,
                                   bool(t.hit),int(any(expr.search(w) for w in t.words)),t.words])
            candidate=[u for u in useful if u[7]]
            def kind(u):
                if not u[3]:return "no lane"
                if lane is None:return "unknown"
                return "guard" if lane in u[3].split("/") else "different"
            flags=sorted(set(map(kind,candidate)))
            result.append(dict(v=v,name=name[:-2],h=h,view=i,borrow=m,at=e["at"],span=[a,z],row=row,guard=g,lane=lane,
                               slot=l,holder=b.root(l),lender=target,place=source,marks=useful,credit=flags))
    return result

if __name__=="__main__":
    work=[(v,str(f.relative_to(base/v))) for v in sys.argv[1:] for f in (base/v).rglob("*.rs.z")]
    with ProcessPoolExecutor(int(os.getenv("JOBS",3))) as pool:
        for (v,f),rows in zip(work,pool.map(scan,work,chunksize=3),strict=True):
            count[v,"files"]+=1
            if rows:count[v,"involved"]+=1
            for q in rows:
                count[v,tuple(q["credit"])]+=1
                print(json.dumps(q,ensure_ascii=False))
    print(count,file=sys.stderr)
