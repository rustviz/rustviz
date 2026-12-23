import sys,os,tempfile,shutil
from pathlib import Path
sys.path.insert(0,"scripts"); import text_truth as t
from concurrent.futures import ThreadPoolExecutor
def one(p):
    p=Path(p); k=Path(sys.argv[2])/(t.named(p).replace("/","__")+".json.gz")
    if k.exists(): return None
    w=Path(tempfile.mkdtemp(prefix="d-"))
    try: return None if t.draw(p,w,k) else t.named(p)
    finally: shutil.rmtree(w)
with ThreadPoolExecutor(4) as ex: print("no page:",[x for x in ex.map(one,open(sys.argv[1]).read().split()) if x])
