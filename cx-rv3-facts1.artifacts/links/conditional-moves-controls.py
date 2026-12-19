"""The source loses the value even when the final store can fail."""
from observe_case import Trial, replace, summary
from rv3_link_conditional_moves import conditional_moves


class Nested(Trial):
    def check_production(self, all_rules, name, owner, index):
        # A separate literal receipt already proves #10 in this example.
        assert self.claim[0] == (10, 27) and index == 27
        assert [(27,), *self.claim[1:]] in all_rules.conclusions
        assert any(c[0] == (10,) and c[2] == "literal owner receives aggregate" for c in all_rules.conclusions)


def check(name, body, index, src, slot, via, leaf, trial=Trial):
    t = trial(conditional_moves, name, body, index)
    for j in (0, 2):
        t.detach(j)
        mark = t.claim[1][j][0]
        m = t.d.marks[mark]
        t.reject([(t.d.marks, mark, replace(m, role="arrow"))], "role")
        t.reject([(t.d.marks, mark, replace(m, endpoints=("other", None)))], "endpoint")
    t.wording(src, "other", 0)
    t.wording("assignment", "call", 1)
    t.wording(slot, "other.1", 1)
    t.wording("moved from " + src, "copied from " + src, 2)
    t.wording(slot, "other.0", 2)
    for i in (leaf, via):
        t.change(i, "move_out", [])
        t.change(i, "copy_type", True)
        t.change(i, "ordinal", 17)
        t.change(i, "type", "Wrong")
        t.change(i, "place", dict(t.b.events[i]["place"], projection=["deref"]))
    t.reject([(t.d.hir, "use", [])], "no resolution")
    return t


def arms(t, peer):
    t.wording("c is true", "c is false", 0)
    t.wording("else branch", "then branch", 5)
    t.change(peer, "move_out", [])
    t.reject([(t.d.hir, "leg", [])], "no arms")
    t.reject([(t.d.hir, "leg", t.d.hir["leg"] * 2)], "duplicate arms")


ctor = "conditional_literal_ctor_part_1267"
a = check(ctor, 8, 7, "d", "_t.0", 11, 7)
arms(a, 9)
for key in ("initializer", "application", "argument", "product_expr", "member_expr"):
    a.reject([(a.d.hir, key, [])], key)
a.change(14, "ordinal", 1)
b = check(ctor, 8, 10, "d", "_t.0", 14, 7)
arms(b, 9)
c = check("conditional_literal_part_1256", 8, 11, "d", "_t.0", 11, 7)
arms(c, 9)
d = check("let_ctor_conditional_1225", 5, 15, "h", "String in z", 16, 8)
arms(d, 10)
d.change(15, "type", "other")
d.change(12, "move_out", [])

early = "staged_residual_drop_1911"
e = check(early, 6, 4, "left", "value.0.0.0", 6, 4)
f = check(early, 6, 27, "left", "value.0.0.0", 27, 4, Nested)
for t in (e, f):
    t.reject([(t.d.hir, "question", [])], "no question")
    t.reject([(t.d.hir, "question", t.d.hir["question"] * 2)], "ambiguous question")
    t.wording("? succeeds", "? fails", 2)
    t.change(19, "op", "Use")
    t.change(17, "callee", "other::branch")
    t.change(11, "ordinal", 1)
f.change(9, "move_out", [])
f.detach(5)
g = check("try_reassign_1151", 13, 2, "y", "pair.0", 23, 2)
g.wording("? succeeds", "? fails", 2)
summary()
