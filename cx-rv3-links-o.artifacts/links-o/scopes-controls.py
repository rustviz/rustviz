"""Sibling storage ends: one path-checked sentence per end, unique choice.

Usage from the worktree: PYTHONPATH=$A:$O/links-o python3 $O/links-o/scopes-controls.py TAG
"""
from observe_case import Trial, replace, summary
from rv3_link_o_scopes import run

WHY = "sibling storage ends, one sentence each"


def test(name, owner, index, group):
    a = Trial(run, name, owner, index, expect=WHY)
    assert tuple(a.claim[0]) == group, a.claim[0]
    for j in range(len(a.claim[1])):
        a.detach(j)
    pos = a.claim[1][0][0]
    mark = a.d.marks[pos]
    a.reject([(a.d.marks, pos, replace(mark, role="call"))], "role")
    return a


# ? residual: early-return sentence names both return lines.
a = test("call_arg_before_try_1195", 10, 96, (96, 104))
a.wording("early on L17 or L18", "early on L17 or L19")
a.wording("early on L17 or L18", "early on L18")
a.wording("When ? returns early on L17 or L18, w", "w")
a.wording("On this path, w", "w")
a.wording(", w ", ", q ")
a.change(104, "place", dict(local=14, projection=[{"field": 0}]))
a.change(96, "place", dict(local=13, projection=[]))
a.reject([(a.b.site(104), "ends_slot", 13)], "ends_slot")
a.reject([(a.b.blocks[43], "real", False)], "departure block not real")

# Break inside a while-let chain: "On the break at L24".
a = test("edition2024/let_chain_use_before_end_1424", 5, 62, (62, 63))
a.wording("break at L24", "break at L23")
a.wording("break at L24", "continue at L24")
a.wording("On this path, _y3", "_y3")
a.wording(", _y3 ", ", _y2 ")

# A let chain: "When matching Some and matching Some and w.len() > 2".
a = test("edition2024/ctor_let_chain_949", 6, 66, (66, 69))
a.wording("w.len() > 2", "w.len() > 3")
a.wording("matching Some and matching Some", "matching None and matching Some")
a.wording("When matching Some and matching Some and w.len() > 2, w", "On this path, w")
a.wording("On this path, w", "w")

# Return through an if branch drawn on its own row and lane.
a = test("geometry_1907/rv3_1907_2711_18_arrow_along_leg", 8, 94, (94, 106))
a.wording("if s4.len() > 1 branch", "if s4.len() > 2 branch")
a.wording("In the if s4.len() > 1 branch, s4", "s4")

# ? return in an or-pattern arm, sentence on the return row's lane.
a = test("combos/try_op_in_arm_after_or_pat_move_drops_moved_binding", 3, 51, (51, 53))
a.wording("On this path, s", "s")
pos = a.claim[1][0][0]
a.reject([(a.d.marks, pos, replace(a.d.marks[pos], line=5))], "fall-through sentence moved to return row")

summary()
