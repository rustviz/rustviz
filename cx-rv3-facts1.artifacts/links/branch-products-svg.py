"""Independently change a source, the common recipient or a condition."""
from svg_replays import run

run([
    ("assign_branch_holder_1455", 3, 74, 0, [("copy of r2", "copy of r1"),
                                           ("When c is true", "When c is false"),
                                           "column", "role", "lane", "row", "hidden"]),
    ("assign_branch_holder_1455", 3, 62, 1, [("Some payload of q", "Some payload of m"),
                                           "row", "hidden"]),
    ("assign_branch_holder_1455", 3, 73, 0, [("else branch", "then branch"), "lane"]),
    ("assign_branch_reborrow_holder_1482", 4, 19, 0, [("*r2", "r2"), "hidden"]),
    ("assign_branch_reborrow_holder_1482", 4, 22, 0, [("requires mut on s1", "requires mut on s2"), "role"]),
    ("assign_branch_reborrow_holder_1482", 7, 39, 2, [("constant", "reference"), "column"]),
    ("assign_branch_reborrow_holder_1482", 11, 56, 1, [("w.o", "w.p"), "row", "hidden"]),
    ("assign_branch_reborrow_holder_1482", 11, 58, 2, [("*r", "*s"), "lane"]),
    ("assign_branch_split_1463", 3, 217, 0, [("When c is false", "When c is true"), "column"]),
    ("known_bugs/1677_drop_holder_rhs", 10, 73, 1, [("When c is false", "When c is true"), "row"]),
    ("assign_branch_struct_fields_1483", 21, 80, 3, [("0 arm", "1 arm"), "hidden"]),
    ("ctor_cond_ref_value_1472", 8, 62, 1, [("When n &amp;gt; 2", "When n &amp;gt; 3"), "role"]),
    ("rv3_1916_drop_holder_short_circuit", 9, 41, 0, [("and d is true", "and d is false"), "hidden"]),
])
