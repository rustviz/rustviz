"""The dot states the supplier and the call carries the mutable borrow."""
from svg_replays import run

a = "assign_unmodelled_place"
b = "copy_write_contract_1966"
c = "edition2024/rv3_1969_00002"
d = "element_write_in_arm"
e = "index_assign"
f = "index_assign_through_ref"
g = "known_bugs/1642_projected_branch_writes"
h = "known_bugs/1686_pattern_else_lender"
j = "struct_literal_moves_1143"
fn = ("String::from", "String::new")
run([
    (a, 8, 53, 0, [("from c", "from v"), "row", "role"]),
    (a, 8, 53, 1, [("v[0]", "v[1]"), "hidden"]),
    (b, 6, 54, 0, [fn, ("xs[0]", "xs[2]"), "hidden"]),
    (b, 6, 66, 1, [("*xs", "xs"), "column"]),
    (c, 5, 179, 0, [fn, "lane", "column"]),
    (c, 5, 188, 1, [("v[0]", "v[1]"), "row"]),
    (d, 3, 85, 0, [fn, ("c is true", "c is false"), "row"]),
    (d, 3, 94, 1, [("w[0]", "u[0]"), "role"]),
    (d, 3, 132, 0, [fn, ("u[0]", "u[1]"), "hidden"]),
    (d, 3, 141, 1, [("c is true", "c is false"), "column"]),
    (d, 3, 149, 0, [fn, ("else branch", "then branch"), "lane"]),
    (d, 3, 158, 1, [("u[1]", "u[0]"), "row"]),
    (e, 5, 88, 0, [("from s", "from t"), "hidden", "lane"]),
    (e, 5, 95, 0, [fn, "role"]),
    (e, 5, 104, 1, [("names[0]", "names[1]"), "row"]),
    (e, 5, 293, 0, [("from p", "from q"), "column", "role"]),
    (f, 4, 14, 0, [("from s", "from t"), "hidden", "row"]),
    (f, 5, 40, 0, [fn, "lane", "role"]),
    (f, 5, 52, 1, [("*r", "r"), "hidden"]),
    (g, 5, 111, 0, [("from value", "from other"), ("Some arm", "None arm"), "hidden"]),
    (g, 5, 121, 0, [fn, ("matches None", "matches Some"), "row"]),
    (g, 5, 132, 1, [("values[0]", "values[1]"), "role"]),
    (h, 3, 67, 0, [("from s", "from t"), "column", "hidden"]),
    (j, 35, 27, 0, [("from a16", "from a15"), (".name", ".id"), "row"]),
    (j, 35, 27, 1, [("v16[0]", "v16[1]"), "lane", "role"]),
])
