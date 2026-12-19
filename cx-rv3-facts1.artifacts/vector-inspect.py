"""Run only the repeated-input/reborrow check on older browser captures."""
from observe_case import *
from rv3_vectors import inspect
from concurrent.futures import ProcessPoolExecutor
import multiprocessing,json,zlib
def one(path):
    src,p=path
    timeline=json.loads(zlib.decompress(p.read_bytes()))["timeline_panel"]
    if "of the new vector" not in timeline and "for vector element" not in timeline:
        return 0,[],0
    d=rb.Drawing(src,p)
    inspect(d)
    return 1,d.issues,d.stats["verified vector reborrow"]
totals=Counter()
with ProcessPoolExecutor(int(os.environ.get("JOBS",3)),mp_context=multiprocessing.get_context("fork")) as pool:
    files=[(base/(family+sys.argv[1]),f)for family in ('','generated-','examples-')
           for f in sorted((base/(family+sys.argv[1])).rglob('*.rs.z'))]
    for inspected,issues,checked in pool.map(one,files,chunksize=7):
        totals.update(files=1,inspected=inspected,flagged=int(bool(issues)),issues=len(issues),verified=checked)
        for i in issues:print(json.dumps(i,ensure_ascii=False))
print(totals,file=sys.stderr)
