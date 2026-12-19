"""Screen both styles of actual nested receiver calls across scopes."""
from observe_case import *
from read import get, files
from rv3_receiver_order import inspect, candidate
from concurrent.futures import ProcessPoolExecutor
import json

def check(job):
    tag,name=job
    hits=get(base/("hit-"+tag)/name)
    n=sum(bool(m.get("hit") and candidate(m["words"][0])) for _,m in hits["list"])
    if not n:
        return n,0,0,[]
    d=rb.Drawing(base/tag,base/tag/name)
    inspect(d)
    return n,d.stats["two-phase call order"],d.stats["receiver chronology"],d.issues

if __name__=="__main__":
    jobs=[(tag,f.relative_to(base/tag))for tag in sys.argv[1:] for f in files(tag)]
    res=Counter(files=len(jobs))
    with ProcessPoolExecutor(int(os.getenv("JOBS",2))) as p:
        for n,ok,chrono,bad in p.map(check,jobs,chunksize=3):
            res["candidates"]+=n
            res["with candidates"]+=bool(n)
            res["matched dots"]+=ok
            res["direct styles"]+=chrono
            res["flags"]+=len(bad)
            res["with flags"]+=bool(bad)
            for x in bad:print(json.dumps(x,ensure_ascii=False))
    print(res,file=sys.stderr)
