"""Keep operand, success and failure attached to the same question mark."""
from dataclasses import replace

from observe_case import Trial, only, summary
from rv3_link_copies import copies
from rv3_link_try import alternatives, named_questions, operator
from rv3_transfers import using


def with_copies(b):
    # Exercise the dedicated receipt and the later fallback together.
    named_questions(b)
    copies(b)


def trial(name, owner, event, word, wrong):
    x = Trial(with_copies, name, owner, event)
    b = x.b
    ix, refs, desc = x.claim
    seen = set()
    for pos, (target, *_) in enumerate(refs):
        if target in seen:
            continue
        seen.add(target)
        x.detach(pos)
        m = x.d.marks[target]
        for key, value in [("role", "line"), ("end", m.line + 1), ("endpoints", ("other", None))]:
            x.reject([(x.d.marks, target, replace(m, **{key: value}))], key)
    x.wording(word, wrong, 1)
    x.reject([(x.d.hir, "question", [])], "no question mark")
    x.reject([(x.d.hir, "use", [])], "unresolved source")
    k = b.conclusions.index(x.claim)
    via = b.placements[k]["via"]
    j = via[0] if desc.startswith("named argument") else via[3]
    c, arg, stage = operator(b, j)
    n = using(b, stage)
    x.change(n, "move_out", [] if b.events[n]["move_out"] else [0])
    x.change(n, "copy_type", not b.events[n]["copy_type"])
    x.change(n, "ordinal", 1)
    x.change(n, "place", dict(local=0, projection=[]))
    x.change(stage, "type", "u128")
    x.change(stage, "constant", True)
    x.change(arg, "move_out", [])
    x.change(arg, "ordinal", 0)
    x.change(arg, "op", "Aggregate")
    x.change(arg, "place", b.events[n]["place"])
    x.change(j, "callee", "std::ops::Try::from_output")
    x.change(j, "type", "u128")
    x.reject([(c.site, "lowering", [])], "wrong desugaring")
    x.reject([(c.block, "lang", "FromResidual")], "wrong lang item")
    x.reject([(c.block, "arguments", [c.site])], "wrong operand span")
    (yes, good), (no, bad), (sw, tag) = alternatives(b, c)
    x.change(sw, "ordinal", 1)
    x.change(tag, "input", b.events[n]["place"])
    test = b.blocks[b.events[sw]["at"][0]]
    x.reject([(test, "tested", b.events[stage]["place"])], "wrong discriminant switched")
    for q in (good, bad):
        x.change(q, "fields", ["1"])
        x.change(q, "ordinal", 1)
        x.change(q, "copy_type", not b.events[q]["copy_type"])
        x.change(q, "move_out", [] if b.events[q]["move_out"] else [0])
    x.change(good, "place", b.events[bad]["place"])
    x.change(bad, "place", b.events[good]["place"])
    x.reject([(b.v[b.events[yes]["place"]["local"]]["pattern"], "lowering", [])], "ordinary pattern")
    if desc.startswith("early"):
        _, _, r, put, moved, ret = ix
        x.change(r, "copy_type", not b.events[r]["copy_type"])
        x.change(put, "constant", True)
        x.change(moved, "move_out", [])
        x.change(moved, "ordinal", 0)
        x.change(ret, "callee", "unrelated")
        x.change(ret, "place", b.events[stage]["place"])
        x.reject([(b.blocks[b.events[ret]["at"][0]], "lang", "TryBranch")], "not a residual")
    elif desc.startswith("named recipient"):
        _, _, r, put = ix
        x.reject([(x.d.hir, "initializer", [])], "unrelated definition")
        x.change(r, "place", b.events[no]["place"])
        x.change(put, "type", "u128")
        x.change(r, "move_out", [] if b.events[r]["move_out"] else [0])
    return x


agg = "aggregate_operand_loans_1657"
other = "combos/let_else_with_try_op_inside_else_block"
both = "combos/try_op_unwraps_option_box_moving_heap_ownership"
src = trial(agg, 26, 6, "a copy of gate", "a copy of r")
src.wording("gate.", "other.", 0)
trial(other, 3, 7, "moved from fallback", "copied from fallback").wording("None arm", "Some arm", 0)
trial(agg, 26, 13, "a copy of gate", "a copy of r").wording("? succeeds", "? fails", 2)
trial("rv3_direct_value_flow", 10, 8, "moved from pending", "moved from r").wording(
    "location empty", "location full", 2)
trial("control_flow_try_1607", 5, 9, "moved from input", "moved from o").wording(
    "success payload", "error payload", 2)
trial(other, 3, 12, "moved from fallback", "moved from input").wording("to fb", "to f", 3)
trial("combos/reborrow_survives_try_op_early_return", 3, 10, "moved from opt", "moved from s").wording(
    "mutable reference", "immutable reference", 2)
trial("borrow_through_aggregate_1340", 45, 114, "a copy of w1", "a copy of w2").wording(
    "immutable reference", "mutable reference", 2)
second = trial(both, 3, 31, "moved from b", "moved from a")
second.wording("two ? operations succeed", "one ? operation succeeds", 2)
second.change(26, "place", second.b.events[5]["place"])
trial(both, 3, 38, "moved from b", "moved from a").wording("next fails", "next succeeds", 2)
trial(other, 3, 16, "moved from fallback", "copied from fallback").wording("? fails", "? succeeds", 2)
trial("try_moves_operand", 3, 17, "moved from r", "moved from o").wording("If the result is Err", "If the result is Ok", 2)
trial(agg, 26, 26, "a copy of gate", "a copy of other").wording("returns None", "returns Some", 2)
same_row = trial("try_two_operands_on_a_line", 3, 41, "moved from b", "moved from a")
same_row.change(16, "place", same_row.b.events[5]["place"])
a, z = (only(e for e in same_row.raw["events"] if e == same_row.b.events[j]) for j in (5, 16))
same_row.reject([(a, "place", z["place"]), (z, "place", a["place"])], "two swapped operands")
same_row.wording("next fails", "next succeeds", 2)
summary()
