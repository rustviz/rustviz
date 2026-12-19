"""Print claim families and full before/after receipts for the changed keys."""
from links.evidence import records,citations
from collections import Counter
from pathlib import Path
import sys,os,json,csv
B=Path(os.environ["B"])
a,b=sys.argv[1:]
with open(B/(b+"-keys.tsv")) as f:
    pick={(s,int(n),int(k)):(suite,old,new) for suite,old,new,s,n,k,*_ in csv.reader(f,delimiter="\t")}
wanted={s for s,_,_ in pick}
families=Counter()
processed=set()
for p,q in zip(records(a),records(b),strict=True):
    s=q["program"]
    assert p["program"]==s
    if s not in wanted:continue
    for x,y in zip(p["events"],q["events"],strict=True):
        key=s,y["body"],y["index"]
        if key not in pick:continue
        suite,old,new=pick[key]
        assert {x["result"],y["result"]}=={"missing","stated"} and (x["result"],y["result"])==(old,new)
        assert x["body"]==key[1] and x["index"]==key[2] and x["at"]==y["at"] and x["k"]==y["k"]
        d,e=(q,y) if new=="stated" else (p,x)
        claims=list(citations(d,e))
        assert claims
        families[suite,new,tuple(sorted(set(c["reason"] for c in claims)))]+=1
        msg={"program":s,"from":old,"to":new,"event":e,"claims":claims}
        print(json.dumps(msg,ensure_ascii=False,separators=(",",":")))
        assert key not in processed
        processed.add(key)
assert processed==pick.keys()
for k,n in sorted(families.items()):print(*k,n,file=sys.stderr)
print(len(processed),"receipts",file=sys.stderr)
