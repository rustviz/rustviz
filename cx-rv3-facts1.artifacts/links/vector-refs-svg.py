from svg_replays import run

block = "assign_block_reborrow_1486"
branch = "assign_branch_reborrow_holder_1482"
join = "branch_holder_1435"
reborrow = "known_bugs/1823_shared_ref_of_mut_siblings"
zero = ("element 0", "element 1")
start = ("starts here", "ends here", "borrowed", "returned")
offer = ("provides", "loses", "supplies", "misses")
kind = ("immutable reference", "mutable reference")
again = ("reborrows", "copies", "reborrow", "copy")
run([
    (block, 3, 40, 0, [start, ("*r", "r"), zero, "row"]),
    (block, 4, 10, 0, [offer, ("mutable reference", "immutable reference"), "column"]),
    (block, 4, 16, 2, [("v2[0]", "v2[1]"), ("on L31", "on L30"), "hidden"]),
    ("assign_branch_holder_1455", 3, 211, 0, [zero, again, "role"]),
    (branch, 5, 43, 0, [("0 arm", "1 arm"), ("*q", "q"), "lane"]),
    (branch, 5, 60, 0, [("requires mut", "needs no mut"), again, zero, "hidden"]),
    (join, 5, 10, 0, [("c is true", "c is false"), kind, "role"]),
    (join, 5, 15, 2, [("c is true", "c is false"), ("v[0]", "v[1]"), "row"]),
    (join, 5, 22, 2, [("on L38", "on L39"), ("else branch", "then branch"), "column"]),
    ("known_bugs/1632_extend_field_loan", 7, 10, 0, [("q.a", "q.b"), start, "hidden"]),
    (reborrow, 11, 8, 0, [("*s", "s"), zero, "row"]),
    (reborrow, 17, 174, 2, [("through r5", "through r6"), ("x5[0]", "x5[1]"), "hidden"]),
    ("literal_holds_refs_1433", 3, 242, 0, [kind, offer, "column"]),
    ("p4_indexed_review", 32, 18, 0, [("*shared", "shared"), start, "role"]),
])
