"""A pattern and an explicit exit in the same sentence require different evidence."""
import hashlib, os,sys
from pathlib import Path
from types import SimpleNamespace
from collections import Counter
sys.path.insert(0,"scripts")
import rv3_readback as rb

R=Path(os.environ["RUNDIR"]);B=R/"big"
rb.args = SimpleNamespace(view=B,work=B/"inspect",tests=Path("rustviz-plugin/tests"),
    combos=R/"dirs/task/ref/combos/programs",generated=B/"generated",examples=B/"examples")
rb.driver=hashlib.sha256(Path("scripts/rv3_attachment_hir.rs").read_bytes()).digest()
rb.viewer=rb.digest(Path("rustviz-lib/src/helpers.js").read_bytes())
cnt=Counter()
cache=B/sys.argv[1]
for case, ident,want,where in ((1975,"s@L21:",15,17),(2461,"h@L50:",23,24)):
    d=rb.Drawing(cache, cache/("generated/seed97001_%06d.rs.z"%case))
    m,=[t for t in d.marks if t.id.startswith(ident) and t.role=="dot"]
    def rejects():
        d.issues=[]
        d.check_exits()
        return any(x['issue']=="N5-line" and x["mark"]==m.id for x in d.issues)
    assert not rejects()
    cnt["observations"]+=1
    words=list(m.words)
    for style in (0,1):
        a,c="L"+str(want),"L"+str(where)
        for k,x,y in (("pattern row",a,c),("exit row",c,a),("predicate","is empty","is nonempty"),
                      ("exit absent"," at "+c,""),("nonexistent exit",c,"L999")):
            assert x in words[style]
            m.words[style]=words[style].replace(x,y)
            assert rejects(), (case, style, k)
            cnt[k]+=1
            m.words[style]=words[style]
    assert not rejects()
print(dict(cnt))
