"""Compare complete rustc stroke diagnostics without hiding old problems.
List every changed warning, including pre-existing resolver/paint cases."""
from pathlib import Path
from collections import Counter
import os,sys,json
base=Path(os.environ['RUNDIR'])/'big'
groups={"variant certainty","wrong variant","wrong variant field","missing definite alternative",
        "wrong block exit condition","moved component readable","unnamed certain component",
        "missing certain component","hedged certain component"}
def load(tag):
    rows=[json.loads(s)for s in (base/(tag+'.jsonl')).open()]
    flagged=[r for r in rows if r['issue']in groups]
    print(tag, len(rows),"diagnostics",len(flagged),"component warnings",
          len({(r['file'],r['mark']) for r in flagged}),"marks",
          len({r["file"]for r in flagged}),"files",file=sys.stderr)
    print(Counter(r["issue"]for r in flagged),file=sys.stderr)
    def key(r):
        return json.dumps({k:v for k,v in r.items()if k!='words'},ensure_ascii=False,sort_keys=True)
    return (Counter(key(r)for r in rows if r["issue"]not in groups),
            Counter(key(r)for r in flagged))
x,y=map(load,sys.argv[1:3])
for category,i in [("other",0),("components",1)]:
    print(category,"unchanged",(x[i]&y[i]).total(),"added",(y[i]-x[i]).total(),
          "removed",(x[i]-y[i]).total(),file=sys.stderr)
    for sign,rows in [("-",x[i]-y[i]),("+",y[i]-x[i])]:
        for key in sorted(rows.elements()):
            print(category,sign,key,sep='\t')
if y[1] or y[0]-x[0]:
    raise SystemExit(1)
