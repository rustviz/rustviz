"""The layout premise and both displayed readings, independently of the proof log."""
import os,sys,json
from observe_case import rb,base,Counter
from rv3_box_layout import inspect
from concurrent.futures import ProcessPoolExecutor
def read(job):
    t,f=job
    d=rb.Drawing(base/t,base/t/(f+".z"))
    inspect(d)
    return d.stats["Box without size premise"], d.stats["nonzero Box payload"], d.issues

if __name__=="__main__":
    tasks=sorted(set((r['tag'],r['program']) for r in map(json.loads,open(sys.argv[1]))))
    stats=Counter(programs=len(tasks))
    with ProcessPoolExecutor(int(os.getenv('JOBS','3')))as p:
        for n,present,issues in p.map(read,tasks,chunksize=5):
            stats["zero or unknown"]+=n
            stats["nonzero"]+=present
            stats["failure"]+=len(issues)
            stats["affected"]+=bool(issues)
            for issue in issues: print(json.dumps(issue,ensure_ascii=False))
    print(dict(stats),file=sys.stderr)
