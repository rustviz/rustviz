"""Challenge the live SVG both through the direct proof and the
previous proof where closing a scope also required a receipt.
"""
import sys, runpy
from pathlib import Path
import svg_replays as svg
from observe_case import rb, base

root = Path(__file__).parent
cases = []
run = svg.run
try:
    svg.run = cases.extend
    runpy.run_path(str(root/"links-o/reused-svg.py"), run_name="__main__")
finally:
    svg.run = run

push = "same_name_bindings_1400"
chain = "edition2024/if_let_chain_reused_name"
assert len(cases) == 13
live = []
for name, owner, event, cite, edits, *extra in cases:
    if (name,owner,event,cite,extra) == (chain,3,7,0,[]):
        # The call supplies the issuance (#7). The dot supplies
        # the end (#42). Hold both to the structure of the dot.
        # A word change on either one must invalidate that phrase.
        assert edits[0] == ("In the Some arm","In the None arm")
        b = svg.read(base/sys.argv[1], name, owner)
        assert b.events[7]["at"] == [2,7] and b.events[42]["at"] == [4,4]
        assert b.events[7]["loan"] == b.events[42]["loan"] is not None
        for i, spans in [(7, [(93,[0,1],[0,1])]), (42, [(93,[0,1],[0,1]),(93,[1,1],[1,1])])]:
            assert [b.conclusions[k][1] for k in b.reasons[i]] == [spans]
        live.append((name,owner,42,0,edits))
        edits = edits[1:]
    if cite == 1:
        if event in (125,11):
            # Last use is now independently proven at the same dot.
            assert (name, owner) in (("for_over_iterator_var",3), ("typed_loan_holders",15))
            b = svg.read(base/sys.argv[1], name, owner)
            k, = b.reasons[event]
            a = b.conclusions[k]
            t, = a[1]
            assert t[0] == {125:55,11:112}[event] and a[2] == "last direct use of current reference"
            cite = 0
        else:
            assert (name,owner,event) == (push,6,88)
            # The receipt now proves the end independently of the
            # scope. Mutate both, then require the original joint case
            # again with the declaration token obscured.
            b = svg.read(base/sys.argv[1], name, owner)
            assert [b.conclusions[k][1][0][0] for k in b.reasons[88]] == [714]
            assert [b.conclusions[k][1][0][0] for k in b.reasons[84]] == [713]
            live.append((name,owner,88,0,[("goes out of scope","stays in scope","leaves scope","stays in scope"),
                                          "column","row","role","hidden"]))
            event, cite = 84, 0
    live.append((name,owner,event,cite,edits,*extra))

view = rb.args.view
run(live)
rb.args.view = view
orig = rb.Drawing
class WithoutDefinition(orig):
    def __init__(self, folder, path):
        super().__init__(folder,path)
        if self.name == chain+".rs":
            key = self.dot_definitions.get(("4",10,""))
            if key:
                assert (key.body,key.local)==(3,6)
                del self.dot_definitions["4",10,""]
            return
        assert self.name == push+".rs"
        h = "32"
        key = (6,28,2017,2018)
        assert any((v.body,v.local,v.start,v.stop) == key for v in self.declared[h])
        assert key[-2:] in self.tokens[h]
        assert any(u[:2] in self.tokens[h] and u[5:7] == key[-2:] for u in self.hir["use"])
        self.tokens[h] = self.tokens[h] - {key[-2:]}
        for k,v in list(self.dot_definitions.items()):
            if k[0] == h and (v.body,v.local,v.start,v.stop) == key:
                del self.dot_definitions[k]
try:
    rb.Drawing = WithoutDefinition
    assert cases[-1][:4] == (push,6,88,1)
    assert cases[2][:4] == (chain,3,7,0)
    run([*cases[:3],cases[-1]])
finally:
    rb.Drawing = orig
