"""Change the text of one condition on just its dot and repeat actual pointer dispatch.
The sibling call can still contribute text to a joint hover.
"""
from links.svg_replays import run, read, base, sys

changes = ["hidden", "row", "column", "source", "role", "lane"]
cases = [
    ("branch_legs_table_review_1866",6,6,0,[("When c is false","When c is true"),*changes]),
    ("known_bugs/1677_drop_holder_rhs",10,76,0,[("When c is true","When c is false"),*changes]),
    ("shapes/str8_match_arm_after_continuation",5,23,0,[("When flag is true","When flag is false"),*changes]),
    ("edition2024/chain_assigns_mut_ref_603",3,29,0,[("r.len() &amp;gt; 3","r.len() &amp;gt; 4"),*changes]),
    ("edition2024/fubatch2_chain_moves_mut_ref_1068",3,35,0,[("r.len() &amp;gt; 3","r.len() &amp;lt; 3"),*changes]),
    ("edition2024/chain_assigns_mut_ref_603",3,40,0,[("(r.len() &amp;gt; 3) is false","(r.len() &amp;gt; 3) is true"),*changes]),
    ("edition2024/progen_1906_1127_45_sibling_holder",3,35,0,[("both tests match None","both tests match Some"),("as_mut","as_ref"),("requires mut on","requires mut in"),*changes]),
]
trials = []
for name,owner,i,cite,edits in cases:
    b = read(base/sys.argv[1],name,owner)
    dot = b.d.marks[b.conclusions[b.reasons[i][0]][1][cite][0]]
    calls = [n for n,m in enumerate(b.d.marks) if m.line == dot.line and m.role == "call"
             and m.handle == dot.handle and m.hit]
    # The marked call can still state the borrowing independently when
    # the receiver is hidden. Challenge every alternative for geometry.
    trials.append((name,owner,i,cite,edits[:-len(changes)]))
    trials.append((name,owner,i,cite,changes,*calls))
run(trials)
