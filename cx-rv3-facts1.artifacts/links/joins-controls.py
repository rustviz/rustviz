"""Require both paths and identify the field, the binding and the point of the join."""
from observe_case import Trial, summary
from rv3_link_joins import joins, named, parts


def trial(name, owner, n):
    a = Trial(joins, name, owner, n)
    b = a.b
    seen = set()
    for j, (k, *_) in enumerate(a.claim[1]):
        if k not in seen:
            a.detach(j)
            seen.add(k)
    for h in ("definition", "initializer", "member_expr", "product_expr", "use"):
        a.reject([(b.d.hir, h, [])], "missing " + h)
    for i in a.claim[0]:
        e = b.events[i]
        a.change(i, "type", "bool")
        if e["k"] == "Move":
            a.change(i, "move_out", [])
            a.change(i, "ordinal", 9)
            a.change(i, "place", dict(local=0, projection=[]))
        else:
            a.change(i, "place", dict(local=0, projection=[]))
            a.change(i, "op", "Cast")
    return a


inner = "conditional_literal_part_1256"
a = trial(inner, 11, 14)
assert a.claim[0] == (7, 6, 11, 9, 8, 14, 13)
a.wording("c is true", "c is false", 1)
a.wording("else branch", "then branch", 2)
a.wording("value moved from d", "value moved from e", 2)
a.wording("into a temporary", "into a call", 4)
a.wording("first field", "second field", 6)
a.change(14, "fields", ["1"])
a.reject([(a.d.hir, "leg", [])], "missing member branch span")
a.reject([(a.b.v[7]["source"], "span", [0, 1])], "different member slot")
a.reject([(a.b.blocks[3], "targets", [[4, 0]])], "stage overwritten on normal path")
a.reject([(a.b.blocks[4], "targets", [[5, 0], [0, 0]])], "competing exit")
a = trial(inner, 14, 17)
a.wording("other than 0", "other than 1", 2)
a.wording("0 arm", "1 arm", 4)

a = trial("labeled_block_pattern_1226", 6, 18)
assert a.claim[0] == (7, 6, 9, 13, 12, 15, 18, 17)
a.wording("L19", "L18", 2)
a.wording("c is false", "c is true", 3)
a.wording("value moved from t", "value moved from s", 5)
a.reject([(a.d.physical, 19, 20)], "different closing row")
a = trial("loop_break_several_tuple", 3, 21)
a.wording("L10", "L11", 2)
a.wording("else branch", "then branch", 5)
a = trial("let_tuple_wild_branch_1011", 3, 27)
a.wording("first field", "second field", 6)
assert a.claim[1][6][0] != a.claim[1][5][0]

a = trial("rv3_mf2_staging_occurrences", 14, 27)
a.wording("second field", "first field", 6)
a.wording("value moved from k", "value moved from h", 2)
goal = named(a.b, 26)
qs, pos = parts(a.b, goal)
assert pos == 1 and len(qs) == 2
for q in qs:
    a.reject([(q.shape, "arity", 1)], "different aggregate arity")
    block = a.b.blocks[a.b.events[q.event]["at"][0]]
    a.reject([(block, "targets", [*block["targets"], [0, 0]])], "different normal target")

a = trial("one_line_arm_rows_1187", 3, 12)
a.wording("second field", "first field", 7)
a.wording("value moved from f", "value moved from h", 2)
a.change(14, "move_out", [])
a.change(27, "fields", ["1"])
a.change(29, "fields", ["0"])
a = trial("rv3_mf2_staging_occurrences", 14, 18)
a.wording("value moved from g", "value moved from f", 6)
a.change(19, "move_out", [])
a.change(20, "move_out", [])
summary()
