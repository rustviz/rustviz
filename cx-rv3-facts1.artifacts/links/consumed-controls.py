"""Test exact ownership loss, source link and receiver or call argument."""
from dataclasses import replace

from observe_case import Trial, only, summary
from rv3_link_consumed import consumed, passage


def trial(file, owner, event, word, wrong):
    x = Trial(consumed, file, owner, event)
    b = x.b
    (n, i, a), refs, desc = x.claim
    j, arg, l, c = passage(b, i)
    assert n == j and arg == a
    for index, (key, *_) in enumerate(refs):
        m = x.d.marks[key]
        x.detach(index)
        x.reject([(x.d.marks, key, replace(m, role="line"))], "mark kind")
        x.reject([(x.d.marks, key, replace(m, end=m.line + 1))], "mark end")
        if index:
            x.reject([(x.d.marks, key, replace(m, endpoints=("wrong", None)))], "source handle")
            continue
        for side in (0, 1):
            labels = list(m.symbols)
            labels[side] = "other"
            x.reject([(x.d.marks, key, replace(m, symbols=tuple(labels)))], "arrow label")
        x.reject([(x.d.tokens, m.endpoints[0], set())], "source token")
        g = only(t.target for t in b.overlays[0, l] if t.m.role == "fn" and t.m.endpoints == m.endpoints
                 and t.m.symbols == m.symbols and t.m.line == m.line and t.m.lane == m.lane)
        glyph = x.d.marks[g]
        x.reject([(x.d.marks, g, replace(glyph, hit=None))], "function unreachable")
        if not desc.startswith("consumed"):
            x.reject([(x.d.tokens, glyph.handle, set())], "missing call token")
    x.wording(word, wrong, 0)
    x.wording("moved", "remains", 1)
    x.reject([(x.d.hir, "use", [])], "missing use")
    x.reject([(x.d.hir, "application", [])], "missing call")
    x.reject([(b.v[l], "names", [])], "wrong binding")
    x.reject([(b.v[l], "copy_type", True)], "copyable binding")
    x.change(i, "type", "u32")
    x.change(i, "op", "Cast")
    x.change(i, "constant", True)
    x.change(n, "move_out", [])
    x.change(n, "copy_type", True)
    x.change(n, "place", dict(local=0, projection=[]))
    x.change(n, "ordinal", 1)
    x.change(a, "type", "u32")
    x.change(a, "move_out", [])
    x.change(a, "place", b.events[n]["place"])
    x.change(a, "ordinal", 0)
    x.change(c.result, "callee", "core::other")
    x.reject([(c.block, "call_source", "OverloadedOperator")], "different call source")
    x.reject([(c.block, "arguments", [c.site] * len(c.block["arguments"]))], "wrong input span")
    if b.events[c.result]["callable"]:
        x.change(c.result, "callable", "FnMut")
        slot = c.args[2]
        pack = b.definition(slot)
        x.change(slot, "move_out", [])
        x.change(slot, "ordinal", 1)
        x.change(pack, "aggregate", {**b.events[pack]["aggregate"], "arity": c.written[-2] + 1})
        x.change(pack, "op", "Use")
        x.reject([(c.block, "method", False)], "no callable method")
    else:
        x.reject([(x.d.hir, "argument", [])], "missing written argument")
    return x


trial("borrow_wording_review_1909", 38, 1, "FnOnce call", "closure call")
trial("combos/generic_fn_once_vs_fn_mut_closure_dispatch", 5, 5, "FnOnce call", "FnMut call")
closure = trial("edition2024/progen_1906_restored_closure", 3, 26, "closure call", "FnOnce call")
closure.wording("consume is true", "consume is false", 1)
closure.reject([(closure.d.hir, "editable", [])], "reassignment without mut")
trial("call_reborrow_kinds", 8, 39, "to t in take", "to s in take")
box = trial("box_holds_mut_ref_1282", 14, 10, "r7 to Box::new", "r8 to Box::new")
box.wording("go is true", "go is false", 1)
box.wording("last direct use", "first direct use", 1)
box.change(12, "also_defines", True)
box.change(12, "place", dict(local=0, projection=[]))
trial("box_holds_mut_ref_1282", 6, 2, "to Box::new", "to Rc::new")
trial("boxed_closure_borrow_1104", 3, 4, "to Box::new", "to Rc::new")
trial("chain_writes_1082", 5, 19, "to chain", "to zip")
arm = trial("exit_after_nested_reinit_1135", 6, 17, "c1 is true", "c1 is false")
arm.reject([(arm.d.hir, "leg", [])], "different arm")
arm.reject([(arm.b.blocks[1], "tested", dict(local=0, projection=[]))], "switch on another variable")
arm.change(3, "ordinal", 1)
arm.change(3, "move_out", [0])
arm.wording("c1 is true", "c1 is false", 1)
one = trial("param_ref_value_column", 5, 8, "argument 1", "argument 2")
two = trial("param_ref_value_column", 5, 14, "argument 2", "argument 1")
one.change(13, "place", one.b.events[14]["place"])
two.change(14, "ordinal", 1)
trial("combos/closure_in_loop_uses_mem_replace_to_stay_fnmut", 5, 12, "argument 2", "argument 1")

# Keep the rejection test after the viewer switches to explicit numbering.
# Replay the old captions, including the implicit receiver, as mutants.
for f, n, old, wrong in (("p21_scan_state", 12, "argument 1", "argument 2"),
                         ("p23_vec_splice", 29, "argument 2", "argument 3")):
    case = Trial(consumed, "shapes/cxrt1_" + f, 3, n)
    case.wording(old, wrong)
summary()
