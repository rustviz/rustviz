"""Check replay status and serialized marks before publishing.

The driver can return successfully after it correctly refused to attach
a corrupted timeline. Count such refusals independently of SVG changes.
"""
from read import *
from concurrent.futures import ProcessPoolExecutor
def read_status(f):
    obj=get(f)
    audit=obj['audit']
    errors=audit['errors']
    counts=collections.Counter(figures=1, errors=len(errors), records=len(audit['records']))
    for gap in audit['gaps']:
        why=gap.get('reason','')
        if why.startswith('recheck:'):
            counts[why]+=1
        if why=='word limit':
            counts['word limit']+=1
    return f,counts,errors

fail=0
for tag in sys.argv[1:]:
    with ProcessPoolExecutor(max_workers=int(os.environ.get('JOBS',2)),mp_context=__import__('multiprocessing').get_context("fork")) as pool:
        total=collections.Counter()
        for f,c,err in pool.map(read_status,files(tag),chunksize=10):
            if err:
                print(tag,f.name,"replay failed",err)
                fail+=1
            total.update(c)
        print(tag,dict(sorted(total.items())),flush=True)
        assert total['figures'] and total['records']
if fail:
    raise SystemExit(1)
