"""Changing an implicit receiver into a numbered argument is a different receipt."""
from dataclasses import replace

import sys

from observe_case import Body, Trial, base, pointer_targets, rb, summary
from rv3_calls import call
from rv3_link_consumed import consumed
from rv3_link_methods import methods
from rv3_link_nested import nested_results
from rv3_products import products


def trial(fn, program, owner, n, result, slot):
    x = Trial(fn, program, owner, n)
    b = x.b
    c = call(b, result)
    assert c.written[-1] == "method" and c.written_position(1) is None
    assert c.written_position(slot) == (slot - 1, len(c.block["arguments"]) - 1)
    for p, (target, *_) in enumerate(x.claim[1]):
        if p and target in [t[0] for t in x.claim[1][:p]]:
            continue
        x.detach(p)
        m = x.d.marks[target]
        x.reject([(x.d.marks, target, replace(m, role="title"))], "mark role")
    x.change(c.args[slot], "ordinal", 1)
    x.change(c.args[slot], "move_out", [])
    x.change(result, "arity", 0)
    x.change(result, "callee", "wrong")
    x.reject([(c.block, "method", False)], "wrong MIR receiver classification")
    for index in (0, slot - 1):
        x.reject([(c.block["arguments"][index], "span", [0, 1])], "changed receiver or argument")
        a = c.argument(index)
        x.reject([(x.d.hir, "argument", [u for u in x.d.hir["argument"] if u != a])],
                 "missing HIR receiver or argument")
    for app in (c.written[:-1] + ("call",), c.written[:-2] + (slot + 4, "method")):
        x.reject([(x.d.hir, "application", [app if a == c.written else a for a in x.d.hir["application"]])],
                 "wrong call syntax or arity")
    if fn == methods:
        reserve, store, active, move, _ = b.placements[b.reasons[n][0]]["via"]
        x.change(active, "place", dict(local=0, projection=[]))
        x.change(reserve, "store", dict(local=0, projection=[]))
        x.change(store, "op", "Cast")
        x.change(move, "move_out", [])
    return x


def reborrow(file, owner, n, result):
    x = trial(methods, file, owner, n, result, 3)
    x.wording("2 of", "3 of")
    x.change(n, "place", dict(local=0, projection=[]))
    x.change(x.claim[0][-2], "auto_ref", False)
    return x


f = "known_bugs/1689_kept_field_loans"
x = trial(products, f, 17, 8, 19, 2)
x.wording("argument 1", "argument 2")
x.wording("element 0", "element 1")
x.change(9, "ordinal", 1)
x = reborrow(f, 17, 10, 19)
x.wording("&extra", "&p")
x = reborrow("known_bugs/1732_stored_loan_kinds", 17, 12, 25)
x.wording("&k", "&j")
x = reborrow("downgraded_ref_into_holder_1570", 7, 15, 23)
x.wording("*r3", "&r3")
shapes = "shapes/cxrt1_"
x = trial(consumed, shapes + "p21_scan_state", 3, 12, 15, 2)
x.wording("argument 1", "argument 2")
x = trial(consumed, shapes + "p23_vec_splice", 3, 29, 31, 3)
x.wording("argument 2", "argument 3")
x = trial(nested_results, shapes + "p25_btree_split_append", 4, 10, 12, 3)
x.wording("argument 2", "argument 3")
x = trial(nested_results, shapes + "p25_btree_split_append", 4, 20, 22, 3)
x.wording("argument 2", "argument 1")
x = trial(methods, "combos/fsm_two_phase_vec_push_enum", 10, 14, 19, 2)
x.wording("receives Index(…)", "receives Index(…) as argument 2")
x.wording("second field", "first field")
x.change(16, "ordinal", 0)
x.change(15, "copy_type", False)
# The very same method uses a different numbering in UFCS syntax.
folder = base / sys.argv[1]
d = rb.Drawing(folder, folder / "method_autoref_receiver.rs.z")
b = Body(d, d.bodies[3], list(pointer_targets(d)))
dot, ufcs = call(b, 17), call(b, 51)
assert dot.block["method"] and ufcs.block["method"]
assert dot.target() == "push_str" and ufcs.target() == "String::push_str"
assert dot.written_position(1) is None and dot.written_position(2) == (1, 1)
assert ufcs.written_position(1) == (1, 2) and ufcs.written_position(2) == (2, 2)
assert dot.written_position(3) is ufcs.written_position(3) is None
print("push_str verified in both dot and UFCS syntax")
summary()
