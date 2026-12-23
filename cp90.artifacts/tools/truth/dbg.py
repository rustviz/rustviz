# dbg.py PROGRAM [body regex]: loans and names
import sys,os,re; sys.path.insert(0,"scripts"); import text_truth as t
from truth.mir import Body; from truth import verdict; from truth.source import Source
T=os.environ["TMPDIR"]
f=next((x for s in ("c2","book","learner","new2") if os.path.exists(f"{T}/sets/{s}.txt") for x in open(f"{T}/sets/{s}.txt").read().split() if t.named(x).split("/")[-1]==sys.argv[1]),sys.argv[1])
d,_=t.dump(f,open(f).read()); pr=verdict.Program(Source(open(f).read()),[Body(x,"x") for x in d])
for b in pr.bodies:
    if len(sys.argv)>2 and not re.search(sys.argv[2],b.name): continue
    print("##",b.name,b.lo,b.hi); print("  names",[(n[0],n[1],n[2],b.locals[n[1][0]]["ety"][:40]) for n in b.names])
    for i,l in enumerate(b.loans):
        st=b.steps(l["at"][0])[l["at"][1]]; print("  loan",i,l["kind"],"quiet" if l.get("quiet") else "", "guard" if b.for_guard(l) else "",b.shown(l["of"]),l["of"],"to",b.shown(l["to"]),l["to"],"L",st["s"][:4],"thru",l.get("thru"))
