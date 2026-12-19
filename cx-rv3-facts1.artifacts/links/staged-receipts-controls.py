"""Test the final delivery only. Neither the lender nor a payload can
be recovered from this receipt of a reference or a fieldless enum."""
from observe_case import Trial, replace, summary
from rv3_link_staged_receipts import prepare, staged, staged_receipts


def trial(f, o, i):
    t = Trial(staged_receipts, f, o, i)
    b = t.b
    n, a, edit = prepare(b, i)
    assert t.claim[0] == (i, n) and len(t.claim[1]) == 1
    t.detach(0)
    k = t.claim[1][0][0]
    m = t.d.marks[k]
    verb, what, extra = staged(b, i, a, edit)
    t.wording(what, "something else", 0)
    t.wording(m.column + " ", "OTHER ", 0)
    for style, old in enumerate(("now holds ", verb + " ")):
        words = list(m.words)
        words[style] = words[style].replace(old, "might get ")
        t.reject([(t.d.marks, k, replace(m, words=words))], "uncertain " + str(style))
    t.reject([(t.d.marks, k, replace(m, role="call"))], "role")
    t.reject([(t.d.marks, k, replace(m, endpoints=("other", None)))], "endpoint")
    if m.lane:
        t.reject([(t.d.marks, k, replace(m, lane=""))], "stripped lane")
    for span in ((m.binding.start, m.binding.stop), edit[6:8]):
        t.reject([(t.d.tokens, m.handle, t.d.tokens[m.handle] - {span})], "token")
    for kind in ("operation", "use"):
        t.reject([(t.d.hir, kind, [])], "lost " + kind)
        t.reject([(t.d.hir, kind, t.d.hir[kind] * 2)], "duplicate " + kind)
    for j in (a, n, i):
        t.change(j, "type", "Other")
        t.change(j, "op", "Cast")
        t.change(j, "place", dict(b.events[j]["place"], projection=["deref"]))
    t.change(n, "move_out", [])
    t.change(n, "ordinal", 1)
    t.change(n, "copy_type", not b.events[n]["copy_type"])
    t.change(n, "k", "Copy")
    t.change(i, "constant", True)
    t.change(i, "place", dict(local=0, projection=[]))
    if extra:
        j, = extra
        e = b.events[j]
        t.change(j, "place", dict(e["place"], projection=[]))
        t.change(j, "store", dict(local=0, projection=[]))
        t.change(j, "kind", "Shared" if e["kind"] != "Shared" else "Mut { kind: Default }")
        t.change(a, "auto_ref", False)
        regions = t.raw["indexed" if e["loan"] is not None else "inferred"]
        t.reject([(regions, str(e["region"]), "")], "missing region")
        if e["loan"] is not None:
            t.reject([(t.raw["loans"][e["loan"]], "store", dict(local=0, projection=[]))], "wrong loan")
        if edit[6:8] == edit[10:12]:
            lhs = b.v[e["place"]["local"]]
            t.reject([(lhs, "lhs", False)], "missing pattern input")
            t.reject([(lhs["pattern"], "span", [0, 1])], "wrong pattern")
            t.reject([(t.d.hir, "definition", [])], "missing temporary definition")
            t.reject([(t.d.hir, "use", [u for u in t.d.hir["use"] if u[:2] != u[5:7]])],
                     "missing temporary use")
    else:
        s = b.events[a]["aggregate"]
        for prop, value in (("adt", "Wrong"), ("name", "Other"), ("arity", 1),
                            ("fields", ["payload"]), ("kind", "struct"), ("destructor", True)):
            t.change(a, "aggregate", dict(s, **{prop: value}))


trial("assign_arm_ref_binding_1327", 3, 89)
trial("assign_branch_mut_ref_arms_1393", 3, 41)
trial("basic_match", 9, 5)
trial("basic_match3", 17, 9)
trial("basic_match4", 17, 19)
trial("borrow_end_nll", 10, 25)
trial("coerced_reborrow_end_1369", 8, 13)
trial("combos/borrow_of_conditionally_initialized_var", 3, 29)
trial("combos/destr_assign_unpacks_ref_field_from_struct_in_loop", 6, 115)
trial("cursor_loop_match_2023", 6, 34)
trial("p4_reference_segments", 38, 25)
trial("ref_swap_keeps_borrow", 3, 37)
trial("reference_loan_holders_1862", 6, 25)
trial("reslice_in_place_1123", 6, 8)
trial("rv3_issues/1572_oneline_else_end_order", 3, 19)
trial("rv3_issues/1739_repoint_both_nested_arms_mut", 3, 33)
trial("rv3_issues/1739_repoint_both_nested_arms_mut", 3, 43)
trial("rv3_issues/1784_try_before_loop_assign", 3, 41)
trial("self_assign_mut_ref_1556", 6, 7)
trial("shared_ref_line_from_literal_1150", 8, 57)
trial("while_let_binding_kinds", 6, 36)
summary()
