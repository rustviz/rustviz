"""Retest the exact citations in newly interleaved readings.

Keep the original worker suite and its rendering-specific offsets in
links/. The only edits here are listed in RUNDIR/DECISIONS.md with the
MIR that determines the expected occurrences.
"""
from pathlib import Path
import sys

def prepare(stem):
    group="links-o" if stem=="counted-controls" else "links"
    src=Path(__file__).parent/group/(stem+".py")
    script=src.read_text()
    def change(old,new):
        nonlocal script
        assert script.count(old)==1
        script=script.replace(old,new)
    if stem=="address-controls":
        change("""assert a.claim[1] == [(238, [2, 1], [2, 1])]
assert a.b.conclusions[only(a.b.reasons[202])][1] == [(238, [4, 1], [4, 1])]""",
        """assert a.claim[1] == [(238, [0, 1], [0, 1])]
assert a.b.conclusions[only(a.b.reasons[202])][1] == [(238, [1, 1], [1, 1])]
assert a.b.events[195]["at"]==[27,9] and a.b.events[202]["at"]==[27,13]
for text in a.d.marks[238].words:
    assert text.index("a in longest") < text.index("b in longest")
    assert text.count("longest’s result")==1
    assert text.index("b in longest")<text.index("longest’s result")<text.rindex("a in longest")<text.rindex("b in longest")
    for formal in ("a", "b"):
        ref=formal+" in longest"
        assert text.count(ref)==2
        assert text.index(ref)<text.rindex(ref)<text.index(" ends",text.rindex(ref))""")
    elif stem=="counted-controls":
        change("""for k in range(3):
    drop_sentence(a, k)""",
        """from rv3_words import clauses
assert a.claim[1]==[(386,[3,1],[3,1])]
m=a.d.marks[386]
for k in (3,4,5):
    drop_sentence(a,k)
    for j,expected in enumerate(("The immutable borrow of s8 ends here.","The immutable borrow of s8 ends.")):
        words=list(m.words)
        clauses_here=clauses(words[j])
        assert len(clauses_here)==6 and clauses_here[k]==expected
        del clauses_here[k]
        words[j]=" ".join(clauses_here)
        a.reject([(a.d.marks,386,replace(m,words=words))],"one style one end fewer")""")
    else:
        raise KeyError(stem)
    return compile(script,str(src),"exec")

if __name__=="__main__":exec(prepare(sys.argv[2]))
