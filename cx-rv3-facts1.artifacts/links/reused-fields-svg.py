"""Read whole, reused and newly supplied fields after changes to the panel."""
from svg_replays import run

a = "self_field_reassign_1411"
b = "struct_reassign_from_self_1508"
c = "known_bugs/1636_self_struct_update"
d = "rv3_issues/1636_struct_update_same_variable"
run([
    (a, 8, 9, 0, [("p.b was moved", "p.a was moved"), "row", "hidden"]),
    (a, 8, 7, 1, [("old value in p.a", "old value in p.b", "Old value in p.a", "Old value in p.b"),
                  ("String::from", "String::new"), "column", "hidden"]),
    (a, 8, 17, 2, [("p.a", "p.b"), "destination", "lane"]),
    (a, 8, 12, 3, [("reuse in the assignment", "a call"), ("p.b", "p.c"), "role", "row"]),
    (a, 9, 18, 0, [("destructor for q", "destructor for p"), "lane", "role"]),
    (a, 9, 11, 2, [("q.b", "q.a"), "hidden", "column"]),
    (b, 10, 20, 1, [("p.b.len()", "p.a.len()"), "no-lane", "source"]),
    (b, 11, 14, 0, [("is true", "is false"), "row", "lane"]),
    (b, 12, 13, 3, [("q.b", "q.a"), "hidden", "destination"]),
    (b, 12, 26, 3, [("else branch", "if branch"), "role", "column"]),
    (b, 12, 30, 1, [("whole value", "saved value"), "row", "hidden"]),
    (b, 13, 15, 2, [("0 arm", "1 arm"), "hidden", "no-lane"]),
    (c, 9, 10, 0, [("use p as a whole", "use q as a whole"), "row", "hidden"]),
    (d, 6, 8, 2, [("String::new", "String::from"), "destination", "role"]),
    (d, 6, 14, 3, [("p.b", "p.a"), "column", "lane"]),
])
