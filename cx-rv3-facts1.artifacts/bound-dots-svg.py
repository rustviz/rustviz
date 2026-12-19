"""Repeat the real pointer dispatch after moving, hiding or changing
the carrier. In the first case the menu also contains its sibling call.
Mutate that trigger independently, never the pre-joined string.
"""
from links.svg_replays import run, read, base, sys

case = "aggregate_iterator_controls_agg7"
drawing = read(base/sys.argv[1], case, 16).d
sibling, = [i for i,m in enumerate(drawing.marks) if m.role == "call" and
            m.line == 20 and m.handle == "16" and "println!" in m.words[0]]
changes = ["hidden", "row", "column", "source", "role", "lane"]
run([
    (case,16,42,0,changes),
    (case,16,42,(0,[sibling]),[("borrows r","borrows q"),("immutably","mutably")],sibling),
    (case,16,92,0,[("r goes","q goes","r leaves","q leaves"),*changes]),
    ("assign_branch_reborrow_holder_1482",3,68,0,[("else branch","then branch"),("*r","*s"),*changes]),
    ("borrow_ends_from_facts_review",4,66,0,[("reference in x","reference in y"),*changes]),
    ("borrow_ends_from_facts_review",4,79,0,[("x goes","s goes","x leaves","s leaves"),*changes]),
    ("box_payload_whole_move_898",4,383,0,[("k == 1","k == 2"),("dropped","copied"),*changes]),
])
