"""Check both cuts, paired alternatives, the call slot and the return edge."""
from observe_case import Trial, replace, summary, only
from rv3_link_phases import mutable_calls, phases
from rv3_paths import backward


def exercise(name, body, issue, index, phrase, change, head=0):
    a = Trial(mutable_calls, name, body, index)
    ph = phases(a.b, issue)
    i, j, k, n = ph.cuts()
    a.detach(head)
    a.wording(phrase, change, head)
    mark = a.claim[1][head][0]
    m = a.d.marks[mark]
    a.reject([(a.d.marks, mark, replace(m, role="call"))], "role")
    a.reject([(a.d.marks, mark, replace(m, endpoints=("wrong", None)))], "endpoint")
    a.change(i, "kind", "Mut { kind: Default }")
    a.change(i, "region", 999999)
    a.change(i, "store", dict(local=0, projection=[]))
    a.change(j, "op", "Use")
    a.change(j, "auto_ref", False)
    a.change(k, "place", dict(local=0, projection=[]))
    if len(a.raw["loans"]) > 1:
        a.change(k, "loan", (a.b.events[k]["loan"] + 1) % len(a.raw["loans"]))
    a.change(n, "ordinal", 0)
    a.change(n, "move_out", [])
    a.change(n, "copy_type", True)
    a.change(n, "type", "&'?100 mut ()")
    loan = a.raw["loans"][a.b.events[i]["loan"]]
    a.reject([(loan, "loan", 99999)], "wrong loan number")
    a.reject([(loan, "activate", loan["at"])], "wrong activation point")
    c = ph.invoke
    a.change(c.result, "callee", "different::call")
    a.reject([(c.block, "callee", "different::call")], "other target")
    pos = a.b.events[n]["ordinal"] - 1
    a.reject([(c.block["arguments"][pos], "span", [0, 1])], "wrong input slot")
    a.reject([(c.block["arguments"][pos], "callsite", [0, 1])], "input callsite")
    # Rebuild the HIR lookup for every new Body. Removing the call and
    # making a second possible call at that span must both prevent a link.
    apps = a.d.hir["application"]
    a.reject([(a.d.hir, "application", [r for r in apps if r != c.written])], "missing HIR call")
    a.reject([(a.d.hir, "application", [*apps, c.written])], "ambiguous HIR call")
    a.reject([(a.d.hir, "argument", [])], "absent HIR argument")
    if ph.end is not None and ("either arm" in m.words[0] or "call borrows" in m.words[0]
                               or "until the call returns" in m.words[0]):
        a.change(ph.end, "imaginary", True)
        if len(a.raw["loans"]) > 1:
            a.change(ph.end, "loan", (loan["loan"] + 1) % len(a.raw["loans"]))
        a.change(ph.end, "successor", [0, 0])
        ends = a.raw["region_exits"]
        edge = [a.b.events[ph.end]["successor"], loan["loan"]]
        assert edge in ends
        a.reject([(a.raw, "region_exits", [entry for entry in ends if entry != edge])], "missing region exit")
    return a


a = exercise("shapes/cr_p27_big15", 3, 322, 6, "push_str", "pop")
b = a.b
assert a.claim[0] == (6, 339, 23, 349)
assert b.conclusions[only(b.reasons[322])][0] == (322, 323, 346, 347)
assert b.conclusions[only(b.reasons[342])][0] == (342, 350)
a.wording("In either arm", "In the then arm", 0)
a.wording("requires mut on acc", "requires mut on r6", 0)
a.wording("method", "operator", 0)
a.change(346, "kind", "Shared")
a.change(23, "loan", 13)
a.change(349, "move_out", [])
a.change(350, "loan", 13)
a.reject([(a.d.hir, "leg", [])], "missing HIR arms")
a.reject([(b.blocks[51], "switch", [["0", 52]]),
          (b.blocks[51], "otherwise", 55)], "swapped outcomes with unchanged edges")
# Add a predecessor that bypasses switch 51. backward must now give
# a different answer, even on a drawing used in prior positive replays.
assert backward(b, 52, 51) == 52
before = b.blocks[0]["targets"]
a.reject([(b.blocks[0], "targets", [*before, [52, 0]])], "extra path")
try:
    b.blocks[0]["targets"] = [*before, [52, 0]]
    other = a.read()
    assert other.forced is not b.forced and backward(other, 52, 51) is None
finally:
    b.blocks[0]["targets"] = before
assert backward(a.read(), 52, 51) == 52
a.reject([(b.blocks[56], "targets", [[0, 0]])], "different join")
a.reject([(b.blocks[52], "targets", [*b.blocks[52]["targets"], [54, 0]])], "normal edge bypasses activation")
a = exercise("aggregate_operand_loans_1657", 31, 12, 38, "requires mut on saved", "requires mut on a")
a.wording("push", "pop", 2)
a.reject([(a.d.hir, "editable", [])], "not mutable")
a = exercise("alias_d_other", 5, 15, 15, "*m", "m")
a.wording("store_second", "store_first", 1)
a = exercise("assign_branch_reborrow_holder_1482", 7, 41, 45, "until", "after")
a = exercise("assign_branch_reborrow_holder_1482", 11, 19, 1, "as_mut", "as_ref")
a = exercise("aggregate_hold_end_1941", 26, 24, 24, "*moved.0", "*moved.1")
a.change(24, "fields", ["1"])
a.reject([(a.d.hir, "field", [])], "other field")
a = exercise("combos/generic_mem_swap_vs_destr_assign_swap", 6, 8, 14, "*b", "*a")
a.change(14, "ordinal", 1)
a = exercise("edition2024/chain_last_use_borrow_end_1279", 5, 12, 0, "Some arm", "None arm")
summary()
