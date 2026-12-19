"""Mixed arm values in a binding and a destructuring assignment."""
from observe_case import Trial, replace, summary
from rv3_link_arm_fields import arm_fields


def check(file, body, index, j):
    a = Trial(arm_fields, file, body, index)
    for cite in {0, j}:
        a.detach(cite)
        k = a.claim[1][cite][0]
        m = a.d.marks[k]
        a.reject([(a.d.marks, k, replace(m, endpoints=("other", None)))], "endpoint")
        a.reject([(a.d.marks, k, replace(m, role="line"))], "role")
    for key in ("leg", "member_expr", "product_expr", "initializer", "definition"):
        a.reject([(a.d.hir, key, [])], "absent " + key)
        a.reject([(a.d.hir, key, a.d.hir[key] * 2)], "duplicate " + key)
    return a


def moved(a, source, operand):
    for i in (source, operand):
        a.change(i, "move_out", [])
        a.change(i, "ordinal", 17)
        a.change(i, "copy_type", True)
        a.change(i, "type", "Other")
    a.reject([(a.d.hir, "use", [])], "unresolved source")


def made(a, i, j):
    a.change(i, "callee", "other::new")
    a.change(j, "ordinal", 17)
    a.change(j, "move_out", [])
    a.change(j, "type", "Other")
    a.change(i, "successor", [0, 0])
    block = a.b.blocks[a.b.events[i]["at"][0]]
    a.reject([(block, "callee", "other::new")], "function")
    a.reject([(a.d.hir, "application", [])], "application")


arms = "one_line_arm_rows_1187"
nested = "destructuring_assign_branches_1253"
a = check(arms, 4, 10, 2)
moved(a, 10, 13)
a.wording("c is true", "c is false", 0)
a.wording("moved from g", "moved from f", 2)
a.wording("second field", "first field", 3)
a.change(27, "fields", ["0"])
b = check(arms, 4, 18, 2)
made(b, 18, 21)
b.wording("String::new", "Vec::new", 0)
b.wording("else branch", "then branch", 0)
c = check(arms, 4, 26, 3)
assert c.claim[0] == (27, 26)
moved(c, 10, 13)
made(c, 18, 21)
c.change(27, "move_out", [])
d = check(arms, 4, 19, 4)
made(d, 18, 21)
d.change(17, "move_out", [])
d.wording("first field", "second field", 3)
d.wording("second field", "first field", 6)
e = check(arms, 6, 17, 2)
e.wording("1 arm", "0 arm", 2)
# The unlabelled default-arm receipt cannot prove a shared read or store.
assert not any(e.b.reasons[k] for k in (9, 12, 13, 35, 36))
f = check(nested, 4, 13, 2)
moved(f, 13, 15)
k = f.claim[1][0][0]
assert f.d.marks[k].lane
for lane in ("", "59.0"):
    f.reject([(f.d.marks, k, replace(f.d.marks[k], lane=lane))], "missing or adjacent arm")
g = check(nested, 5, 22, 2)
moved(g, 22, 26)
g.wording("d is true", "d is false", 0)
g.wording("moved from t", "moved from s", 2)
h = check(nested, 5, 45, 7)
assert h.claim[0] == (38, 37, 43, 42, 46, 45)
moved(h, 10, 14)
moved(h, 22, 26)
made(h, 30, 33)
for n in (38, 43, 46):
    h.change(n, "move_out", [])
for n in (37, 42, 45):
    h.change(n, "type", "Other")
h.reject([(h.d.hir, "operation", [])], "no reassignment")
i = check(nested, 5, 32, 2)
made(i, 30, 33)
made(i, 31, 34)
j = check("value_if_arm_reads_then_yields_1410", 11, 52, 2)
j.wording("L96", "L95", 2)
summary()
