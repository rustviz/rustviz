"""Screen named question operands and temporary reborrows on actual pointer targets."""
from observe_case import *
from read import get, files
from rv3_operand_order import inspect, candidate
from concurrent.futures import ProcessPoolExecutor
import json
if os.environ.get("VIEWER"):
    rb.viewer=rb.digest(Path(os.environ["VIEWER"]).read_bytes())

def check(job):
    tag,name=job
    hits=get(base/("hit-"+tag)/name)
    n=sum(bool(m.get("hit") and candidate(m["words"])) for _,m in hits["list"])
    if not n:
        return n,Counter(),[]
    d=rb.Drawing(base/tag,base/tag/name)
    inspect(d)
    return n,d.stats,d.issues

if __name__=="__main__":
    jobs=[(tag,f.relative_to(base/tag))for tag in sys.argv[1:] for f in files(tag)]
    res=Counter(inputs=len(jobs))
    with ProcessPoolExecutor(int(os.getenv("JOBS",2))) as p:
        for n,stats,bad in p.map(check,jobs,chunksize=4):
            res["candidates"]+=n
            res["with candidates"]+=bool(n)
            res.update(stats)
            res["flags"]+=len(bad)
            res["with flags"]+=bool(bad)
            for x in bad:print(json.dumps(x,ensure_ascii=False))
    print(res,file=sys.stderr)
