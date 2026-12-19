"""Conditional aggregate receipts, lender evidence and path coverage."""
from dataclasses import replace
import sys

from observe_case import Body, Trial, base, pointer_targets, rb, summary
from rv3_link_branch_products import branch_products, branches
from rv3_link_issuance import starts


def read(b):
    starts(b)
    branch_products(b)


def trial(name, owner, n, put):
    x = Trial(read, name, owner, n)
    b = x.b
    edit, sent, writers = branches(b, put)
    seen = set()
    for index, (target, *spans) in enumerate(x.claim[1]):
        m = x.d.marks[target]
        if target not in seen:
            x.detach(index)
            for key, val in [("endpoints", (None, None)), ("end", m.end + 1), ("role", "line")]:
                x.reject([(x.d.marks, target, replace(m, **{key: val}))], key)
            seen.add(target)
        for style, (j, size) in enumerate(spans):
            assert size == 1
            cue, text = b.by_target[target].words[style][j]
            words = list(m.words)
            words[style] = words[style].replace(cue + text, "Unrelated event.")
            x.reject([(x.d.marks, target, replace(m, words=words))], "style " + str(style))
    for key in ("leg", "operation", "use"):
        x.reject([(x.d.hir, key, [])], key)
    l = b.events[sent]["place"]["local"]
    x.reject([(b.v[l]["source"], "span", [1, 2])], "scratch span")
    x.change(put, "op", "Cast")
    x.change(put, "type", "()")
    x.change(sent, "copy_type", not b.events[sent]["copy_type"])
    x.change(sent, "move_out", [])
    x.change(sent, "ordinal", 1)
    for w in writers:
        block = b.blocks[b.events[w]["at"][0]]
        x.reject([(block, "targets", block["targets"] + [[0, 0]])], "other edge")
        x.change(w, "type", "()")
    return x


def loan(x, n):
    e = x.b.events[n]
    data = x.raw["inferred" if e["loan"] is None else "indexed"]
    x.reject([(data, str(e["region"]), "")], "region")
    x.change(n, "store", dict(local=0, projection=[]))
    x.change(n, "kind", "Fake")


name = "assign_branch_holder_1455"
a = trial(name, 3, 74, 74)
a.wording("When c is true", "When c is false", 0)
a.wording("When c is true", "When c is false", 1)
a.wording("else branch", "then branch", 2)
a.wording("copy of r2", "copy of r1", 0)
a.wording("Some payload of q", "Some payload of m", 1)
a.reject([(a.d.hir, "argument", [])], "missing argument")
a.change(61, "aggregate", dict(a.b.events[61]["aggregate"], variant=0, name="None"))
a.change(62, "ordinal", 1)
a.change(62, "move_out", [])
a.change(62, "copy_type", False)
a.change(59, "move_out", [1])
a.change(59, "copy_type", False)
a.change(58, "type", "()")
loan(a, 64)
loan(a, 66)
a.change(71, "auto_ref", False)
trial(name, 3, 61, 74)
trial(name, 3, 73, 74)
r = "assign_branch_reborrow_holder_1482"
p = trial(r, 4, 19, 22)
loan(p, 15)
p.change(16, "auto_ref", False)
p.change(1, "place", dict(local=0, projection=[]))
p.change(1, "loan", 0)
p.reject([(p.raw["loans"][6], "activate", [4, 4])], "timing")
p.wording("*r2", "r2", 0)
p.wording("*r2", "r2", 1)
u = trial(r, 4, 22, 22)
u.wording("requires mut on s1", "requires mut on s2", 0)
t = trial(r, 7, 39, 39)
t.reject([(t.d.hir, "member_expr", [])], "missing member")
t.wording("t.0", "t.1", 1)
t.wording("constant", "reference", 2)
t.wording("t.1", "t.0", 5)
w = trial(r, 11, 56, 72)
w.wording("*r", "*s", 2)
w.wording("Some payload of w.o", "Some payload of w.p", 1)
w.change(2, "place", dict(local=0, projection=[]))
trial(r, 11, 58, 72)
s = trial("assign_branch_split_1463", 3, 217, 226)
s.wording("When c is false", "When c is true", 0)
s.change(8, "type", "u8")
s.change(207, "ordinal", 1)
s.reject([(s.b.blocks[18], "tested", None)], "tested place")
d = trial("known_bugs/1677_drop_holder_rhs", 10, 73, 93)
d.change(60, "copy_type", False)
d.wording("When c is false", "When c is true", 1)
trial("assign_branch_struct_fields_1483", 9, 89, 89)
k = trial("assign_branch_struct_fields_1483", 21, 80, 80)
k.wording("other than 0", "other than 1", 1)
k.wording("0 arm", "1 arm", 3)
trial("rv3_1916_drop_holder_field", 13, 47, 47)
v = trial("ctor_cond_ref_value_1472", 8, 62, 76)
v.wording("When n > 2", "When n > 3", 1)
v.wording("copy of rq", "copy of q", 0)
c = trial("rv3_1916_drop_holder_short_circuit", 9, 41, 54)
assert not c.b.reasons[54]
c.wording("and d is true", "and d is false", 0)

# Two identical starts on the same dot for different fields.
folder = base / sys.argv[1]
drawing = rb.Drawing(folder, folder / "rv3_1921_drop_holder_overwrite.rs.z")
b = Body(drawing, drawing.bodies[10], list(pointer_targets(drawing)))
b.prove()
assert branches(b, 76)
assert all(not b.reasons[n] and not b.rows[n]["rule"]
           for n in (36, 37, 43, 44, 50, 51, 52, 53, 54, 60, 61, 67, 68, 69, 76, 77))
summary()
