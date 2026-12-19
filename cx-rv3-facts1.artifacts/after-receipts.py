"""Keep the workers' last-use mutations. Require both proven versions,
now including the visibly ordered old/reset/final p on a receiver call.
The original helper asserts silence on older unqualified captions.
"""
import sys,runpy
from pathlib import Path
import repointed_cases as original
from svg_replays import base,read
from rv3_link_o_repointed import pair,witnesses
from rv3_observe import only
A=Path(__file__).parent
def chronological():
    b=read(base/sys.argv[1],"nrfix2_twophase_repoint",7)
    ns=[127,138]
    l=b.events[127]["place"]["local"]
    assert b.root(l)=="p" and pair(b,*ns,l) and b.source(132)=="p = &mut d"
    assert b.reaches(124,127) and not b.reaches(124,138) and b.reaches(132,138)
    assert [b.events[n]["at"]for n in (*ns,132)]==[[18,7],[18,17],[18,13]]
    t=only(t for t in b.participants[l] if t.m.line==24 and t.m.role=="dot"
            and t.m.column=="p" and t.m.hit and "current reference in p before reassignment." in t.m.words[0])
    for seq,old,new,edit in zip(t.words,
        ("This is the last direct use of the current reference in p before reassignment.",
         "Last direct use of the current reference in p before reassignment."),
        ("This is the last direct use of the reference in p.", "Last direct use of p."),
        ("p receives a mutable reference to d.", "Store a mutable reference to d in p."), strict=True):
        assert seq.count(("",old))==seq.count(("",new))==seq.count(("",edit))==1
        assert seq.index(("",old))<seq.index(("",edit))<seq.index(("",new))
    assert len(list(witnesses(b,ns,l,24)))==1
    assert all(b.reasons[n] and not b.rows[n]["rule"] for n in ns)
    return True
if __name__=="__main__":
    original.chronological=chronological
    case=sys.argv[2]
    assert case in ("repointed-controls","repointed-svg")
    runpy.run_path(str(A/"links-o"/(case+".py")),run_name="__main__")
