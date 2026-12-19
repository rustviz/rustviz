"""Change one premise at a time, including each history independently."""
from dataclasses import replace

from observe_case import Trial, summary
from rv3_link_possible import possible


def trial(file, owner, n):
    x = Trial(possible, file, owner, n)
    b = x.b
    end = b.events[n]
    assert x.claim[0] == (n,)
    i, a, *more = b.placements[b.reasons[n][0]]["via"]
    q = b.events[i]
    num = q["loan"]
    x.detach(0)
    x.wording("possible", "definite", 0)
    x.change(i, "region", -1)
    x.change(i, "place", dict(local=0, projection=[]))
    x.change(i, "store", dict(local=0, projection=[]))
    x.change(a, "op", "Cast")
    x.change(a, "type", "bool")
    x.change(n, "imaginary", True)
    x.change(n, "place", dict(local=0, projection=[]))
    x.change(n, "successor", end["at"])
    if len(b.raw["loans"]) > 1:
        x.change(n, "loan", (num + 1) % len(b.raw["loans"]))
    x.reject([(x.d.hir, "use", [])], "wrong HIR origin")
    x.reject([(b.raw["loans"][num], "kind", "fake")], "borrow set kind")
    exits = b.raw["region_exits"]
    x.reject([(b.raw, "region_exits", [u for u in exits if u != [end["successor"], num]])],
             "missing region exit")
    indexed = b.raw["indexed"]
    region = str(q["region"])
    x.reject([(indexed, region, indexed[region] + ", bb%d[%d]" % tuple(end["successor"]))],
             "NLL still live on successor")
    x.reject([(b.blocks[q["at"][0]], "real", False)], "no route through issuer")
    target = x.claim[1][0][0]
    dot = b.d.marks[target]
    for attr, val in [("role", "title"), ("endpoints", (dot.handle, dot.handle))]:
        x.reject([(b.d.marks, target, replace(dot, **{attr: val}))], attr)
    if q["k"] == "Reservation":
        active, send, _ = more
        x.change(active, "place", dict(local=0, projection=[]))
        x.change(send, "ordinal", 17)
        x.reject([(b.raw["loans"][num], "activate", q["at"])], "wrong activation")
    return x


f = "aggregate_hold_end_1941"
x = trial(f, 13, 48)
x.wording("borrow of b", "borrow of a")
x.reject([(x.b.blocks[3], "targets", [[5, 0]])], "no bypass")
x.reject([(x.b.blocks[3], "targets", [[4, 0]])], "only bypass")
x.reject([(x.b.blocks[4], "cleanup", True)], "bypass enters cleanup")
x.reject([(x.b.blocks[3], "invalid", [4])], "invalid bypass")
x = trial(f, 14, 72)
x.wording("created for rb", "created for ra")
x.reject([(x.b.blocks[3], "targets", [[6, 0]])], "always live")
x.reject([(x.b.blocks[3], "targets", [[4, 0]])], "always released")
exits = x.b.raw["region_exits"]
x.reject([(x.b.raw, "region_exits", [e for e in exits if e != [[4, 0], 1]])], "missing earlier cut")
x = trial("aggregate_operand_loans_1657", 17, 27)
x.wording("possible mutable borrow of *p", "possible immutable borrow of *p")
x = trial("rv3_facts_review_1833", 44, 27)
x.wording("borrow of x", "borrow of y")
x = trial("p4_owner_segments_review", 17, 66)
x.wording("pair.b", "pair.a")
x.change(3, "fields", ["a"])
x = trial("arm_binding_value_1327", 7, 75)
x.wording(" created for d2", "")
x = trial("assign_branch_keeps_ref_1430", 3, 218)
x.wording("is false and b.len()", "is true and b.len()")
x.change(217, "op", "Use")
g = "rv3_issues/1750_if_arms_mixed_kinds"
x = trial(g, 3, 30)
x.wording("In the None arm", "In the Some arm")
x.change(28, "variants", [])
x.reject([(x.b.blocks[5], "tested", dict(local=0, projection=[]))], "another discriminant")
x = trial(g, 3, 36)
x.wording("In the Some arm", "In the None arm")
x = trial("combos/enum_mut_ref_moved_into_enum_variant", 10, 33)
x.wording("In the Buf arm", "In the Empty arm")
x = trial("ctor_cond_assign_holder_1470", 8, 153)
x.wording("After the loop", "Before the loop")
x = trial("branch_extended_temp_1397", 25, 70)
x.wording("When d is false", "When d is true")
summary()
