"""CP54. Resolve a caption naming the inner loop, independently of the row of the exit."""
from dataclasses import replace

from observe_case import Trial, summary
from rv3_link_branch_ends import branch_ends
from rv3_paths import loop_result, outcomes


def nested(file, owner, n, inner, outer):
    x = Trial(branch_ends, file, owner, n)
    b = x.b
    key = b.reasons[n][0]
    issue, store, disc, call = b.placements[key]["via"]
    e = b.events[n]
    label = "the loop on L" + str(inner)
    x.wording(label, "the loop on L" + str(outer))
    x.wording(label, "the loop")
    x.wording(label, "the inner loop")
    x.wording("runs out of items", "takes another item")
    x.detach(0)
    pos = x.claim[1][0][0]
    m = x.d.marks[pos]
    x.reject([(x.d.marks, pos, replace(m, role="line"))], "wrong role")
    x.reject([(x.d.marks, pos, replace(m, endpoints=("other", None)))], "different endpoint")
    cycles = x.d.hir["cycle"]
    row = x.d.physical[inner]
    outer_row = x.d.physical[outer]
    assert row != outer_row
    x.reject([(x.d.physical, inner, outer_row)], "outer display row")
    x.reject([(x.d.hir, "cycle", [h for h in cycles if h[2] != row])], "no inner loop")
    x.reject([(x.d.hir, "cycle", [h for h in cycles if h[2] != outer_row])], "no enclosing loop")
    x.reject([(b.site(call), "lowering", [])], "not a lowered for")
    x.reject([(b.blocks[b.events[call]["at"][0]], "lang", None)], "not Iterator::next")
    x.reject([(b.site(disc), "callsite", [0, 1])], "different loop extent")
    x.change(disc, "input", b.events[issue]["place"])
    x.change(store, "op", "Cast")
    x.change(n, "imaginary", True)
    x.change(issue, "place", dict(local=0, projection=[]))
    x.change(n, "place", dict(local=0, projection=[]))
    exits = b.raw["region_exits"]
    x.reject([(b.raw, "region_exits", [u for u in exits if u != [e["successor"], e["loan"]]])], "no NLL exit")
    bb = e["at"][0]
    case, = [c for c in outcomes(b, bb) if c[3] == bb and loop_result(b, c) == call]
    x.reject([(b.blocks[case[2]], "tested", dict(local=0, projection=[]))], "wrong discriminant")
    x.reject([(b.blocks[case[2]], "switch", [])], "missing test of None")


nested("breakless_loop_return_1041", 4, 25, 20, 19)
nested("combos/labeled_loop_borrow_released_on_break_outer", 3, 122, 6, 4)
nested("combos/labeled_loop_break_drops_inner_refcell_guard_before_outer_mut", 4, 100, 8, 6)
nested("n2_note_lanes", 6, 24, 44, 43)
summary()
