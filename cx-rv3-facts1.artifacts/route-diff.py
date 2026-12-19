"""Count the literal generic path heading on pointer hits, and separately in records.

Print every affected hit (one row for both styles), and count cases where
a single hit uses the heading repeatedly. No completeness credit here.
"""
from read import *
from collections import Counter
from concurrent.futures import ProcessPoolExecutor
import multiprocessing
root=Path(os.environ["RUNDIR"])/"big"

def inspect(job):
    src,f=job
    d=get(root/src/f)
    hits=get(root/("hit-"+src)/f)
    observations=[]
    stats=Counter(figures=1)
    a=d["audit"]
    for r in a["records"]:
        if any("on this path," in r[s].lower() for s in ("explain","brief")):
            stats["records"]+=1
    stats["figures_records"]=int(bool(stats["records"]))
    for gap in a.get("unproved",[]):
        if "recheck:" in gap["reason"]:stats[gap["reason"]]+=1
    for i,m in hits["list"]:
        if not m.get("hit"):continue
        counts=[s.lower().count("on this path,") for s in m["words"]]
        if any(counts):
            stats["hits"]+=1
            stats["repeated"]+=int(max(counts)>1)
            stats["Explain"]+=counts[0]
            stats["Brief"]+=counts[1]
            observations.append((str(f)[:-2],i,m["id"],*counts,*m["words"]))
    stats["figures_hits"]=int(bool(stats["hits"]))
    stats["figures_repeated"]=int(bool(stats["repeated"]))
    return stats,observations

if __name__=="__main__":
    inputs=[(s,f.relative_to(root/s))for s in sys.argv[1:] for f in files(s)]
    accum=Counter()
    with ProcessPoolExecutor(max_workers=int(os.environ.get("JOBS",3)),mp_context=multiprocessing.get_context("fork")) as procs:
        for counts,rows in procs.map(inspect,inputs,chunksize=10):
            accum.update(counts)
            for row in rows:print(*row,sep="\t")
    print(dict(accum),file=sys.stderr)
