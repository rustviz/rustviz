import sys,os,re; sys.path.insert(0,"scripts"); import text_truth as t
from truth.mir import Body; from truth import verdict; from truth.source import Source
f,lo,hi=sys.argv[1],int(sys.argv[2]),int(sys.argv[3])
d,_=t.dump(f,open(f).read()); pr=verdict.Program(Source(open(f).read()),[Body(x,"x") for x in d])
for b in pr.bodies:
    if not (b.lo<=lo<=b.hi): continue
    print("##",b.name,[(n[0],n[1],n[2]) for n in b.names])
    for i in sorted(b.real):
        for j,s in enumerate(b.steps(i)):
            if s["k"]in("nop","fake","live"): continue
            if lo<=s["s"][0]<=hi or lo<=s["s"][2]<=hi: print((i,j),s["k"],str({k:v for k,v in s.items() if k not in("k","fop")})[:190],"->",b.edges(i) if j==len(b.steps(i))-1 else "")
