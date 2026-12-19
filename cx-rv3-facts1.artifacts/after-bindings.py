"""Exercise both proofs where newly visible binding tokens overlap.

Retain the independent worker tests, including the no-token fallback,
and pin the exact production witness for each of these occurrences.
"""
from pathlib import Path
import runpy
import sys


# Compare the new token-resolved reading with the old independent
# fallback. Never inject a binding. Take just the competing resolution
# away and require the entire old proof and every old mutation again.
from observe_case import Body, Trial as OriginalTrial, pointer_targets

END = "lexical end on each arrival"
USE = "last direct use of current reference"
CASES = {
    # (name, owner, index): (bb, statement, local, target, first, reason)
    ("shared_column_scope_end",3,46): (5,0,3,115,0,END),
    ("shared_column_let_new_binding",6,45): (3,7,3,112,0,END),
    ("edition2024/shared_name_in_chain_969",3,29): (9,5,5,221,0,"one lexical close after a let chain"),
    ("edition2024/shared_name_in_chain_969",3,30): (11,0,5,221,0,END),
    ("cond_holder_local_ref_1475",3,52): (9,3,14,784,0,END),
    ("else_if_let_same_name_else_let",3,142): (15,7,31,27,0,END),
    ("for_tuple_pattern_borrow",3,59): (16,9,19,30,0,"formatting borrow of exact place"),
    ("for_tuple_pattern_borrow",3,64): (16,11,20,33,0,USE),
    ("for_tuple_pattern_borrow",3,130): (21,7,20,34,0,END),
    ("same_name_bindings_1400",3,34): (9,4,11,604,0,USE),
    ("same_name_bindings_1400",6,51): (13,3,14,711,0,END),
    ("assign_branch_reborrow_holder_1482",3,50): (11,1,17,872,2,USE),
    ("assign_branch_struct_fields_1483",9,74): (7,7,23,673,0,END),
}


class BothReadings(OriginalTrial):
    def read(self):
        case = self.d.name.removesuffix(".rs"), self.raw["body"], self.index
        if not hasattr(self, "b") and case in CASES:
            block, point, local, at, first, reason = CASES[case]
            d = self.d
            production = Body(d,self.raw,list(pointer_targets(d)))
            production.prove()
            c = production.events[self.index]
            assert c["at"] == [block,point] and c["place"]["local"]==local
            actual = [production.conclusions[k] for k in production.reasons[self.index]]
            ids = (59,60) if reason=="formatting borrow of exact place" else (self.index,)
            span = [(at,[first,1],[first,1])]
            assert actual==[[ids,span,reason]],(case,actual)
            m = production.by_target[at].m
            assert m.hit and m.role=="dot" and (m.binding.body,m.binding.local)==(case[1],local)
            assert d.dot_definitions.pop((m.handle,m.line,m.lane))==m.binding
            # A separate use still proves this declaration. Require the
            # rule for a missing definition token on the actual operand.
            if case in (("same_name_bindings_1400",3,34),("same_name_bindings_1400",6,51)):
                token = m.binding.start, m.binding.stop
                extra = d.tokens[m.handle] - {token}
                assert token in d.tokens[m.handle] and any(
                    u[:2] in extra and u[4]==production.owner and u[5:7]==token for u in d.hir["use"])
                d.tokens[m.handle] = extra
            print("first reading",case,actual)
        return super().read()


def prepare(stem):
    root = Path(__file__).parent
    other = stem in ("cycles-controls","inputs-controls","fixedpaths-controls","bindings-controls")
    src = root/("links-o" if other else "links")/(stem+".py")
    original = src.read_text()
    if stem in ("issuance-controls", "exits-controls"):
        original = runpy.run_path(str(root/"after-conditions.py"))["update"](stem,source=True)
    if stem=="inputs-controls":
        original = runpy.run_path(str(root/"after-receiver.py"))["update"](stem,source=True)
    if other or stem=="exits-controls":
        line, = [s for s in original.splitlines() if s.startswith("from observe_case import ") and "Trial" in s]
        original = original.replace(line, line+"\nTrial = BothReadings")
        return compile(original,str(src),"exec")
    if stem=="issuance-controls":
        old = """assert a.claim[1] == [(749, [2, 1], [2, 1])]
assert [a.b.conclusions[i][1] for i in a.b.reasons[29]] == [[(749, [0, 1], [0, 1])]]"""
        new = """assert a.b.events[20]["at"] == [3, 2] and a.b.events[29]["at"] == [5, 2]
assert a.claim[1] == [(749, [4, 1], [4, 1])]
assert [a.b.conclusions[i][1] for i in a.b.reasons[29]] == [[(749, [1, 1], [1, 1])]]
for seq in a.b.by_target[749].words:
    assert len(seq)==6
    assert [cue for cue, _ in seq]==["In the else branch, "]*3+["When flag is true, "]*3
    for start in (0, 3):
        assert "last direct use" in seq[start][1]
        assert "*r" in seq[start+1][1]
        assert "reborrow through r ends" in seq[start+2][1]"""
    elif stem=="parameter-patterns-controls":
        old = 'x.reject([(x.d.hir, "use", [])], "resolved use token")'
        new = """m=x.d.marks[131]
h=m.handle
assert (m.binding.body,m.binding.local,m.binding.start,m.binding.stop)==(5,2,92,93)
assert x.claim==[(2,1),[(131,[1,1],[1,1])],"projected argument supplied to a pattern"]
assert x.b.events[1]["at"]==[0,1]
assert x.b.events[1]["place"]==dict(local=2,projection=[])
assert x.b.events[2]["place"]==dict(local=1,projection=[dict(field=0)])
both=x.d.tokens[h]
assert both=={(92,93),(153,154)}
use=(153,154,3,3,5,92,93,3,3,"a")
at=x.d.hir["use"].index(use)
try:
    x.d.tokens[h]=both-{(92,93)}
    through_use=x.read()
    assert [through_use.conclusions[k] for k in through_use.reasons[1]]==[x.claim]
    x.reject([(x.d.hir, "use", [])], "resolved use token")
    x.reject([(x.d.tokens,h,set())], "neither token")
    x.reject([(x.d.hir["use"],at,(*use[:5],0,1,*use[7:]))], "other use binding")
finally:
    x.d.tokens[h]=both"""
    else:
        raise KeyError(stem)
    assert original.count(old)==1
    return compile(original.replace(old,new),str(src),"exec")


if __name__=="__main__":
    exec(prepare(sys.argv.pop()))
