"""Inventory every numbered argument at the final hover surface.
Do not assume the rendering's attachment row equals the call row."""
from observe_case import *
from read import get,files
from rv3_calls import call
import csv,re
out=csv.writer(sys.stdout,delimiter="\t",lineterminator="\n")
out.writerow("tag file hit target mark matching_methods Explain Brief".split())
for tag in sys.argv[1:]:
    for f in files("hit-"+tag):
        numbered=[]
        for j,m in get(f)["list"]:
            if any(re.search(r"\bargument \d+",w,re.I) for w in m["words"]):
                numbered.append((j,m))
        if not numbered:continue
        root=base/tag
        rel=f.relative_to(base/("hit-"+tag))
        d=rb.Drawing(root,root/rel)
        names=[]
        for row in d.bodies.values():
            b=Body(d,row,[])
            for k in b.kind["CallResult"]:
                c=call(b,k)
                if c and c.written and c.written[-1]=="method":
                    label=(c.function,b.body,k,c.written[2],c.written[3])
                    names.append(label)
        counts[tag,"numbered files"]+=1
        for j,m in numbered:
            methods=[p for p in names if any(
                re.search(r"(?:[aA]rgument \d+ of "+re.escape(p[0])+r"\b|\b"+re.escape(p[0])+r" receives [^.]* as argument \d+|for argument \d+.*?\b"+re.escape(p[0])+r"\b)",w)
                for w in m["words"])]
            counts[tag,"numbered targets"]+=1
            if methods:counts[tag,"same method name"]+=1
            out.writerow([tag,str(rel)[:-2],int(bool(m.get("hit"))),j,m["id"],methods,*m["words"]])
print(counts,file=sys.stderr)
