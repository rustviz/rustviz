"""Differentiate the callable receiver, its packed arguments and the result."""
from observe_case import Trial, only, replace, summary
from rv3_calls import call
from rv3_link_callable_inputs import callable_inputs
from rv3_observe import LEND


def trial(f, owner, a, name, *extras):
    t = Trial(callable_inputs, f, owner, a)
    b = t.b
    put, j = t.claim[0]
    assert put == a
    e = b.events[a]
    i = only(b.peers(e["at"], LEND))
    q = b.events[i]
    c = call(b, j)
    family = b.events[c.result]["callable"]
    trait = "FnMut" if family == "Fn" else "Fn"
    n = c.args[2]
    pack = b.definition(n)
    shape = b.events[pack]["aggregate"]
    l = q["place"]["local"]
    slot = e["place"]["local"]
    k = t.claim[1][0][0]
    m = t.d.marks[k]
    assert m.role == "call"
    h = only(s.target for s in b.participants[l] if s.m.role == "dot" and s.m.handle == m.handle
             and s.m.line == m.line and s.m.lane == m.lane)
    anchor = t.d.marks[h]
    t.reject([(t.d.marks, h, replace(anchor, hit=None))], "missing loan dot")
    t.reject([(t.d.marks, h, replace(anchor, column="sibling"))], "different receiver")
    if anchor.words != m.words:
        end = only(r for r in b.kind["LoanEnd"] if b.events[r]["at"] == b.events[j]["at"])
        t.change(end, "imaginary", True)
        for style in (0, 1):
            words = anchor.words.copy()
            words[style] = words[style].replace("ends", "starts")
            t.reject([(t.d.marks, h, replace(anchor, words=words))], "separate end")
    # Change every carrier, so disagreement alone cannot reject the swap.
    carriers = (k, h) if anchor.words == m.words else (k,)
    for style, phrase in enumerate(("to " + ("the closure in " if q["fields"] else "") + name,
                                    name + " borrowed")):
        words = m.words.copy()
        assert phrase in words[style]
        words[style] = words[style].replace(phrase, "other borrowed" if style else "to other")
        t.reject([(t.d.marks, x, replace(t.d.marks[x], words=words)) for x in carriers], "receiver")
    t.detach(0)
    t.reject([(t.d.marks, k, replace(m, role="dot"))], "role")
    t.reject([(t.d.marks, k, replace(m, endpoints=("other", None)))], "source")
    if m.lane:
        t.reject([(t.d.marks, k, replace(m, lane=""))], "missing path")
    t.reject([(t.d.tokens, m.handle, set())], "unlinked input")
    t.reject([(t.d.hir, "use", [])], "missing use")
    t.reject([(t.d.hir, "application", [])], "missing application")
    if q["fields"]:
        t.reject([(t.d.hir, "field", [])], "missing field")
        t.change(i, "fields", ["sibling"])
        t.change(i, "place", dict(local=l, projection=[dict(field=1)]))
    else:
        t.wording(family + " call", trait + " call", 0)
    kind = "immutable" if family == "Fn" else "mutable"
    t.wording(kind, "unrelated", 0)
    for word in extras:
        t.wording(word, "other", 0)
    t.reject([(b.v[slot], "copy_type", not b.v[slot]["copy_type"])], "reference type")
    t.reject([(b.v[slot], "ty", "&u16")], "local type")
    t.reject([(b.v[l], "names", [])], "wrong binding")
    if q["loan"] is not None:
        loan = b.raw["loans"][q["loan"]]
        t.reject([(loan, "place", dict(local=slot, projection=[]))], "other loan")
        t.reject([(b.raw["loans"], q["loan"], dict(loan, activate=[0, 0]))], "two-phase")
        table = b.raw["indexed"]
    else:
        table = b.raw["inferred"]
    t.reject([(table, str(q["region"]), "")], "outside region")
    t.change(i, "store", dict(local=l, projection=[]))
    t.change(i, "kind", "Shared" if family == "FnMut" else "Mut { kind: Default }")
    t.change(a, "auto_ref", False)
    t.change(a, "type", "&'?4 u16")
    t.change(a, "place", dict(local=l, projection=[]))
    t.change(j, "type", "&'?4 u16")
    t.change(j, "move_out", [])
    t.change(j, "copy_type", not b.events[j]["copy_type"])
    t.change(j, "place", b.events[n]["place"])
    t.change(j, "ordinal", 2)
    t.change(n, "ordinal", 0)
    t.change(n, "move_out", [])
    t.change(n, "type", "bool")
    t.reject([(shape, "kind", "array")], "argument bundle")
    t.reject([(shape, "arity", shape["arity"] + 1)], "argument count")
    t.change(c.result, "callable", trait)
    t.change(c.result, "callee", "std::ops::FnOnce::call_once")
    t.reject([(c.block, "arguments", c.block["arguments"][::-1])], "argument order")
    t.reject([(c.block, "method", False)], "method")
    t.reject([(c.block, "call_source", "OverloadedOperator")], "source of call")


trial("closure_arg_ref_captures", 5, 2, "f")
trial("closure_arg_ref_captures", 5, 10, "f")
trial("bkfix3_review", 24, 2, "f")
trial("rv3_capture_body_writes", 3, 2, "f")
trial("boxed_closure_borrow_1104", 10, 19, "g")
trial("boxed_closure_borrow_1104", 16, 13, "k")
trial("boxed_closure_drop_1107", 8, 21, "n")
trial("closure_field_call", 11, 9, "w.f")
trial("closure_mutex_795", 4, 4, "*f")
trial("closure_return_move", 9, 6, "a")
trial("closure_return_move", 9, 57, "m")
trial("combos/closure_captures_rc_clone_to_outlive_original", 8, 16, "add")
trial("combos/generic_fn_once_vs_fn_mut_closure_dispatch", 3, 12, "g")
trial("combos/reborrowing_fnmut_closure_via_mut_ref_in_loop", 3, 2, "f")
trial("shapes/cxrt1_p07_generic_closure_field", 6, 8, "task.run", "requires mut on task")
trial("shapes/cxrt1_p07_generic_closure_field", 6, 23, "task.run")
trial("shapes/v13b_f17_fnmut_counter", 3, 25, "f", "each pass")
summary()
