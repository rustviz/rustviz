"""Loss, destination and expansion identity on an input to vec!."""
from observe_case import Trial, replace, summary
from rv3_link_vector_moves import vector_moves


def check(f, o, key, read, send, call, name, slot, *, repeat=False):
    t = Trial(vector_moves, f, o, key)
    t.detach(0)
    i = t.claim[1][0][0]
    m = t.d.marks[i]
    t.reject([(t.d.marks, i, replace(m, role="arrow"))], "role")
    t.reject([(t.d.marks, i, replace(m, endpoints=("other", None)))], "endpoint")
    t.reject([(t.d.tokens, m.handle, set())], "definition token")
    t.wording("moved from " + name, "moved from another", 1)
    t.wording(slot, "other field", 1)
    t.change(call, "callee", "other::from_elem")
    t.change(call, "successor", [0, 0])
    t.change(call, "type", "std::vec::Vec<Other>")
    t.reject([(t.b.site(call), "macros", [["unrelated", "other"]])], "wrong macro")
    if not repeat:
        t.reject([(t.b.site(send), "macros", [["different", "vec"]])], "other expansion")
    for j in (read, send):
        t.change(j, "move_out", [])
        t.change(j, "copy_type", True)
        t.change(j, "ordinal", 37)
        t.change(j, "type", "Other")
        t.change(j, "place", dict(t.b.events[j]["place"], projection=["deref"]))
    keys = ("application", "argument") if repeat else ("member_expr", "product_expr")
    for h in ("definition", "editable", "use", *keys):
        t.reject([(t.d.hir, h, [])], "missing " + h)
        t.reject([(t.d.hir, h, t.d.hir[h] * 2)], "duplicate " + h)
    return t


mixed = "known_bugs/1682_mixed_vec_elements"
a = check(mixed, 5, 12, 9, 12, 18, "item", "element 1")
a.change(2, "callee", "other::new_uninit")
a.reject([(a.b.site(12), "macros", [["different", "vec"]])], "array expansion")
b = check(mixed, 7, 8, 8, 15, 22, "yes", "element 0")
b.wording("flag is true", "flag is false")
c = check(mixed, 7, 34, 31, 34, 40, "no", "element 1")
c.wording("else branch", "then branch")
for x in (b, c):
    i = x.claim[1][0][0]
    x.reject([(x.d.marks, i, replace(x.d.marks[i], lane=""))], "stripped lane")
d = check("vec_macro_moves", 5, 21, 19, 21, 20, "w", "repeated value", repeat=True)
d.change(20, "arity", 1)
e = check("shapes/v13_s39_big150", 21, 69, 54, 69, 80, "melon", "element 2")
e.wording("Added", "Deleted")
e.change(56, "ordinal", 1)
e.change(55, "aggregate", dict(e.b.events[55]["aggregate"], name="Deleted"))
f = check("struct_literal_moves_1143", 31, 4, 3, 8, 13, "a12", "field name")
f.change(4, "aggregate", dict(f.b.events[4]["aggregate"], fields=["other"]))
g = check("vec_element_evaluation_1682", 3, 2, 3, 18, 25, "item", "element 0")
assert g.b.site(2)["line"] != g.b.site(18)["line"]
h = check("move_evaluation_review", 11, 3, 3, 16, 15, "s", "repeated value", repeat=True)
j = check("staged_residual_drop_1911", 22, 3, 4, 26, 33, "first", "element 0")
for x, send, branch in ((h, 16, 8), (j, 26, 9)):
    assert not x.b.reasons[send] and len(x.claim[0]) == 2
    x.reject([(x.d.hir, "question", [])], "lost question")
    x.change(branch, "op", "Use")
summary()
