from observe_case import rb,base,Body,pointer_targets
from rv3_guard_positions import inspect
from concurrent.futures import ProcessPoolExecutor
from collections import Counter
import json,sys,os
from pathlib import Path

if os.getenv("COMPARE_VIEWER"):
 rb.viewer=rb.digest(Path(os.environ["COMPARE_VIEWER"]).read_bytes())

def readmark(x):
 v,name=x
 root=base/v
 d=rb.Drawing(root,root/(name+".z"))
 inspect(d)
 return x,d.stats["guard pattern and lane"],d.stats["guard operand lane"],d.issues

if __name__=="__main__":
 files=set()
 if sys.argv[1]=="all":
    for v in sys.argv[2:]:
        for f in (base/v).rglob("*.rs.z"):
            rel=f.relative_to(base/v).with_suffix("")
            if any(s.startswith("guard ") for s in (rb.args.work/"hirlog"/rel).read_text().splitlines()):
                files.add((v,str(rel)))
    lines=[]
 else:
    lines=(base/(sys.argv[1]+".jsonl")).read_text().splitlines()
 for line in lines:
    r=json.loads(line)
    files.add((r["v"],r["name"]))
 totals=Counter(files=len(files))
 with ProcessPoolExecutor(int(os.getenv("JOBS",2))) as p:
    for name,good,ops,bad in p.map(readmark,sorted(files),chunksize=4):
        totals["matched"]+=good
        totals["guard operand lane"]+=ops
        totals["flags"]+=len(bad)
        if bad:totals["with flags"]+=1
        for r in bad:print(json.dumps(r,ensure_ascii=False))
 print(totals,file=sys.stderr)
