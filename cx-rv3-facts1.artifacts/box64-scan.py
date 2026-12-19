"""Audit all allocation wording on assembled hover surfaces in both styles."""
from read import get,files,Path,os,sys,json
from concurrent.futures import ProcessPoolExecutor
from collections import Counter
import re,zlib
def check(job):
    tag,file=job
    panel=get(file)
    name=str(file.relative_to(b/tag))[:-2]
    records=[]
    if flag=="v2":
        texts=get(b/("hit-"+tag)/(name+".z"))["list"]
    else:
        if "timeline_panel" not in panel:
            return "failed",[]
        from xml.etree import ElementTree as ET
        texts=[(i,dict(id=m.get("data-rv-id"),words=[m.get("data-tooltip-text",""),m.get("data-tooltip-brief","")]))for i,m in enumerate(ET.fromstring(panel["timeline_panel"]).iter())]
    for i,m in texts:
        if any(re.search(r"allocat|\bheap\b",w,re.I)for w in m["words"]):
            records.append(dict(tag=tag,program=name,id=m["id"],i=i,hit=bool(m.get("hit")),words=m["words"]))
    return ("ok",records)
b=Path(os.environ["RUNDIR"])/"big"
flag=sys.argv[1]
assert flag in ("v2","default")
if __name__=="__main__":
    tasks=[(t,f)for t in sys.argv[2:]for f in files(t)]
    stats=Counter()
    with ProcessPoolExecutor(int(os.getenv("JOBS","2")))as p:
        for status,items in p.map(check,tasks,chunksize=10):
            stats[status]+=1
            stats["programs"]+=bool(items)
            stats["targets"]+=len(items)
            stats["reachable"]+=sum(i["hit"] for i in items)
            for item in items:print(json.dumps(item,ensure_ascii=False))
    print(flag,dict(stats),file=sys.stderr)
