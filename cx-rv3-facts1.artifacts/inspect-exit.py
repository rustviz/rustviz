"""Run just the CP57 lexical and short-circuit readers on a prior release."""
from observe_case import *
from read import files
from rv3_lexical_ends import inspect
from rv3_short_circuit import inspect as short
import multiprocessing
from concurrent.futures import ProcessPoolExecutor
import json
def one(f):
    d=rb.Drawing(base/tag,f)
    inspect(d); short(d)
    return d.stats,d.issues
extras=rb.args.examples
for tag in sys.argv[1:]:
    rb.args.examples=Path(__file__).parent/{"review51":"review51"}.get(
        tag.split("-")[0],tag.split("-")[0]+"-extra") if tag.split("-")[0] in (
        "review51","question","method","loops","stress57") else extras
    counts=Counter()
    seq=files(tag)
    assert seq
    with ProcessPoolExecutor(3,mp_context=multiprocessing.get_context("fork")) as pool:
        for stats,issues in pool.map(one,seq,chunksize=5):
            counts.update(stats)
            for item in issues:
                print(json.dumps(dict(tag=tag,**item),ensure_ascii=False))
    print(tag,len(seq),dict(counts),file=sys.stderr)
