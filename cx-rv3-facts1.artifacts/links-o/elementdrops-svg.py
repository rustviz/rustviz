"""Change the address, the old element, the path or the order of effects."""
from svg_replays import run

effect = ("old element of ", "new element of ")
order = ("before storing", "after storing", "before replacing", "after replacing")
end = (" ends", " starts")
index = ("[0]", "[1]")
arm = "element_write_in_arm"
match = "known_bugs/1642_projected_branch_writes"
run([
    # The viewer brings the IndexMut clause from the coincident call node.
    ("assign_unmodelled_place", 8, 144, (0, [54]), [index, ("mutably", "immutably", "Mutable", "Immutable")], 54),
    (arm, 3, 155, (0, [142]), [("[1]", "[0]"), ("else branch", "then branch")], 142),
    (match, 5, 261, (0, [166]), [index, ("Some arm", "None arm")], 166),
    ("try_reassign_1151", 10, 104, (0, [134]), [index, ("? succeeds", "? fails")], 134),
    ("assign_unmodelled_place", 8, 50, 1, [order, effect, end, "role", "row", "lane", "column", "hidden"]),
    ("copy_write_contract_1966", 6, 238, 1, [("*xs", "xs"), order, "column", "row"]),
    ("index_assign_through_ref", 4, 11, 1, [effect, ("*dst", "dst"), end, "row", "hidden"]),
    ("index_assign", 5, 549, 1, [order, end, "row", "role"]),
    (arm, 3, 91, 1, [effect, ("c is true", "c is false"), order, "lane", "no-lane", "row"]),
    (arm, 3, 311, 1, [("else branch", "then branch"), order, "no-lane", "column"]),
    (match, 5, 108, 1, [("Some arm", "None arm"), effect, "role", "lane", "no-lane"]),
    (match, 5, 252, 1, [order, ("matches None", "matches Some"), end, "row", "column", "hidden"]),
    ("try_reassign_1151", 10, 34, 1, [("? succeeds", "? fails"), effect, order, "row", "column"]),
])
