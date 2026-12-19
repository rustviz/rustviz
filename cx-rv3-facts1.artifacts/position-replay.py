"""Replay visible method claims. Report each target, style and support."""
from observe_case import *
from read import files,get
from rv3_positions import inspect,position,constructed,saved
from concurrent.futures import ProcessPoolExecutor
import json


def one(pair):
    tag,f=pair
    hits=get(f)["list"]
    result=Counter({(tag,"figures"):1})
    if not any((position.search(w) or constructed.search(w) or saved.search(w)) for _,m in hits
               if m.get("hit") for w in m["words"]):
        return result,[]
    if tag.startswith(("method-","methods-")):
        rb.args.examples=Path(__file__).parent/"method-extra"
    elif tag.startswith("stress57-"):
        rb.args.examples=Path(__file__).parent/"stress57-extra"
    else:
        rb.args.examples=base/"examples"
    raw=base/tag/f.relative_to(base/("hit-"+tag))
    d=rb.Drawing(base/tag,raw)
    inspect(d)
    result[tag,"examined"]+=1
    result[tag,"checked"]+=d.stats["checked method input"]
    result[tag,"findings"]+=len(d.issues)
    return result,[dict(build=tag,**q) for q in d.issues]


if __name__=="__main__":
    totals=Counter()
    with ProcessPoolExecutor(int(os.getenv("JOBS",3))) as pool:
        for stat,issues in pool.map(one,((s,f) for s in sys.argv[1:] for f in files("hit-"+s)),chunksize=4):
            totals.update(stat)
            for issue in issues:
                print(json.dumps(issue,ensure_ascii=False))
    print(totals,file=sys.stderr)
