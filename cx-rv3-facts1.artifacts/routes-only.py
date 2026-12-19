import multiprocessing
import os,json,sys,subprocess as sp
from concurrent.futures import ProcessPoolExecutor
from collections import Counter
from types import SimpleNamespace
from pathlib import Path
sys.path.insert(0,"scripts")
import rv3_readback as rb
from rv3_routes import inspect
root=Path(os.environ['B'])
source=Path(os.getenv("GENERATED","scripts/attachment-tests/routes"))
rb.args=SimpleNamespace(view=root,work=root/'inspect',tests=Path('rustviz-plugin/tests'),
                        combos=Path(os.environ['F'])/'combos/programs',generated=root/'generated',examples=source if sys.argv[1].startswith(("p-","routes-")) else root/'examples',strokes_only=False)
rb.viewer=rb.digest(Path('rustviz-lib/src/helpers.js').read_bytes())
rb.driver=rb.hashlib.sha256(Path('scripts/rv3_attachment_hir.rs').read_bytes()).digest()
def one(item):
    r,f=item
    d=rb.Drawing(r,f)
    inspect(d)
    return d.issues,d.stats
allf=[(root/tag,f) for tag in sys.argv[1:] for f in sorted((root/tag).rglob('*.rs.z'))]
ct=Counter()
with ProcessPoolExecutor(mp_context=multiprocessing.get_context("fork"),max_workers=int(os.environ.get('JOBS',3))) as proc:
 for issues,stats in proc.map(one,allf,chunksize=10):
    ct.update(stats)
    for item in issues:print(json.dumps(item,ensure_ascii=False),flush=True)
print(len(allf),ct,file=sys.stderr)
