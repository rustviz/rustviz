"""Require every recovered credit to depend on its own selected arm."""
from observe_case import Trial,summary,replace
from rv3_inventory import loc

def prove(b):
    b.prove()

x=Trial(prove,"ref_static_lender_branches",5,31,expect="direct use ends on this switch target")
x.equivalent(0,"In the _ arm","In the 1 arm")
marks=x.d.marks
copies=[k for k,m in enumerate(marks) if m.words==marks[x.claim[1][0][0]].words and m.hit]
assert [marks[k].role for k in copies]==["dot","call"]
for attr,value in [("line",1),("hit",None),("lane","999.0"),("end",1),("column","z")]:
    x.reject([(marks,k,replace(marks[k],**{attr:value})) for k in copies],attr)
x.wording("In the _ arm","In the 1 arm")
x.wording("In the _ arm","In the 0 arm")
x.wording("In the _ arm, ","")
x.change(31,"successor",[8,0])
x.change(31,"imaginary",True)
x.reject([(x.b.sites[loc((7,0))],"macros",[])],"no expansion")
x.reject([(x.b.sites[loc((7,0))],"callsite",[561,567])],"other arm")
x.reject([(x.b.sites[loc((9,0))],"span",[556,557])],"other scalar")
x.reject([(x.b.blocks[6],"otherwise",9)],"different fallback")
x.reject([(x.b.blocks[6],"switch",[["1",8],["0",9]])],"transposed branch")
x.reject([(x.d.hir,"leg",[])],"no source arms")

x=Trial(prove,"combos/nested_match_diverging_inner_inits_outer",3,40,expect="drop no runtime destructor")
x.detach(0)
x.wording("On return at L7","On return at L9")
x.wording("when the None arm runs","when the Some(s) arm runs")
x.wording("when the None arm runs","when the Some(1) arm runs")
x.wording("when the None arm runs","in the None arm")
x.reject([(x.d.legs,(3,"17.1"),x.d.legs[3,"17.0"])],"opposite nested arm")
x.reject([(x.b.sites[loc((10,0))],"span",[297,304])],"wrong incoming statement")
summary()
