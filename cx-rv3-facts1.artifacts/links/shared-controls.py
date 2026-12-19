"""Prove the two distinct shared inputs and each actual lender exit."""
from observe_case import Trial, counts, replace, summary
from rv3_calls import call
from rv3_link_shared import retires, shared


def test(name, owner, index, expected, old, new):
    a = Trial(shared, name, owner, index)
    assert a.claim[0] == expected
    a.detach(0)
    a.wording(old, new, 0)
    pos = a.claim[1][0][0]
    mark = a.d.marks[pos]
    a.reject([(a.d.marks, pos, replace(mark, role="call"))], "role")
    a.reject([(a.d.marks, pos, replace(mark, endpoints=("wrong", None)))], "endpoint")
    a.reject([(a.d.hir, "application", [])], "no HIR call")
    a.reject([(a.d.hir, "use", [])], "no HIR uses")
    return a


small = "shapes/cr_p27_big15"
a = test(small, 3, 310, (310, 313, 315), "through r6", "through r9")
a.wording("*r6", "*r7", 0)
a.wording("len", "push", 0)
a.change(310, "kind", "Mut { kind: Default }")
a.change(310, "loan", 12)
a.change(313, "op", "Use")
a.change(313, "auto_ref", False)
a.change(315, "move_out", [])
a.change(315, "ordinal", 0)
a.change(315, "copy_type", False)
a.change(314, "callee", "other::method")
a.reject([(a.raw["inferred"], "53", "bb50[8]}")], "region does not reach call")
a.reject([(a.raw["inferred"], "53", "bb50[8..=9], bb51[0]}")], "region extends past return")
assert a.b.rows[311]["rule"] == "C10" and not a.b.reasons[311]

# Keep the already-constructed inventory fixed. Rebuilding it would
# independently remove the end and mask a faulty link-side check.
method = call(a.b, 314)
points = a.raw["inferred"]
original = points["53"]
assert retires(a.b, 310, method) == 311
try:
    for changed in ("bb50[8..=9], bb51[0]}", "bb51[0], bb50[8..=9]}"):
        points["53"] = changed
        assert retires(a.b, 310, method) is None, changed
        counts["fixed inventory, live successor"] += 1
finally:
    points["53"] = original

a = test(small, 3, 330, (331, 330), "slice", "field")
a.wording("push_str", "push", 0)
a.wording("r6.len() > 6", "r6.len() > 7", 0)
a.change(324, "region", 53)
a.change(328, "op", "Use")
a.change(330, "type", "&'?178 [u8]")
a.change(330, "callee", "other::deref")
a.change(331, "ordinal", 0)
a.change(331, "copy_type", False)
a.change(331, "move_out", [])
a.change(334, "place", dict(local=81, projection=["deref"]))
a.change(337, "op", "Use")
a.change(340, "ordinal", 1)
a.change(340, "move_out", [])
a.reject([(a.b.blocks[53]["arguments"][1], "span", [917, 920])], "wrong outer argument")
a.reject([(a.b.blocks[52], "call_source", "Normal")], "explicit Deref")
a.reject([(a.b.blocks[52]["arguments"][0], "span", [917, 920])], "wrong coercion input")
a.reject([(a.b.blocks[51], "switch", [["0", 52]]), (a.b.blocks[51], "otherwise", 55)], "wrong test outcome")

a = test(small, 3, 341, (320, 341), "both paths", "one path")
a.wording("for r6", "for r7", 0)
a.change(308, "region", 54)
a.change(309, "op", "Use")
a.change(321, "successor", [52, 0])
a.change(321, "imaginary", True)
a.change(329, "also_defines", True)
a.change(338, "successor", [0, 0])
for n in (320, 341):
    a.change(n, "imaginary", True)
    a.change(n, "loan", 11)
    a.change(n, "place", dict(local=1, projection=[]))
    q = a.b.events[n]
    gone = [q["successor"], q["loan"]]
    ends = a.raw["region_exits"]
    a.reject([(a.raw, "region_exits", [e for e in ends if e != gone])], "lost region exit")
a.reject([(a.b.blocks[52], "targets", [*a.b.blocks[52]["targets"], [55, 0]])], "another normal edge")
a.reject([(a.b.blocks[51], "tested", dict(local=1, projection=[]))], "not a bool")
a = test("combos/overwrite_variable_while_borrowed_fails_until_nll_end", 3, 7,
         (7, 16), "of s", "of r")
a.change(8, "place", dict(local=2, projection=[]))
a = test("assert_macro_args_817", 3, 244, (244, 253), "for r2", "for r1")
a.change(250, "also_defines", True)
a = test("lifetime_inside_arg_1084", 9, 2, (2, 5, 7), "is_empty", "len")
a.change(7, "move_out", [])
summary()
