"""Do not mistake supplying an index for borrowing its result."""
from observe_case import Trial, only, replace, summary
from rv3_link_index_receivers import consumer, index_receivers, subscript


def trial(f, o, n):
    t = Trial(index_receivers, f, o, n)
    b = t.b
    q = only(q for i in b.kind["CallResult"] if (q := subscript(b, i))
             and n in (q.result, q.stage))
    assert q and not any(b.events[z]["k"] == "Borrow" for z in t.claim[0])
    t.detach(0)
    ix = t.claim[1][0][0]
    m = t.d.marks[ix]
    t.reject([(t.d.marks, ix, replace(m, role="arrow"))], "role")
    t.reject([(t.d.marks, ix, replace(m, endpoints=("other", None)))], "endpoint")
    if m.lane:
        t.reject([(t.d.marks, ix, replace(m, lane=""))], "stripped lane")
    for span in ((m.binding.start, m.binding.stop), q.op[6:8]):
        t.reject([(t.d.tokens, m.handle, t.d.tokens[m.handle] - {span})], "token")
    for k in ("operation", "use"):
        t.reject([(t.d.hir, k, [])], "lost " + k)
        t.reject([(t.d.hir, k, t.d.hir[k] * 2)], "duplicate " + k)
    t.wording(q.text, "other[8]", 0)
    e = b.events[q.loan]
    p = e["place"]
    if p["projection"]:
        t.wording("*" + m.column, m.column)
    t.change(q.loan, "place", dict(p, projection=[] if p["projection"] else ["deref"]))
    t.change(q.stage, "op", "Use")
    t.change(q.stage, "auto_ref", False)
    t.change(q.moved, "ordinal", 3)
    t.change(q.moved, "move_out", [])
    t.change(q.moved, "copy_type", q.mutable)
    t.change(q.result, "callee", "other::index")
    t.change(q.result, "type", "&Other")
    t.change(q.result, "successor", [0, 0])
    if e["loan"] is not None:
        t.reject([(b.raw["loans"][e["loan"]], "kind", "other")], "changed loan")
    regions = b.raw["indexed" if e["loan"] is not None else "inferred"]
    t.reject([(regions, str(e["region"]), "")], "lost region")
    if n == q.result:
        via, moved, call = consumer(b, q)
        j = via[0]
        assert len(t.claim[1]) == 2
        t.wording(call.function, "unrelated", 1)
        t.wording("reborrow", "copy", 1)
        t.change(j, "place", dict(b.events[j]["place"], projection=[]))
        t.change(via[1], "auto_ref", False)
        t.change(moved, "ordinal", 3)
        t.change(moved, "move_out", [])
        t.change(call.result, "callee", "other::call")
        for k in ("application", "argument"):
            t.reject([(t.d.hir, k, [])], "lost " + k)
        if q.mutable:
            t.reject([(b.raw["loans"][b.events[j]["loan"]], "activate", None)], "lost activation")
            t.change(via[2], "place", dict(b.events[j]["place"], projection=[]))
    else:
        assert t.claim[0] == (q.stage, q.moved) and len(t.claim[1]) == 1


trial("index_reborrow_through_ref", 4, 37)
trial("index_reborrow_through_ref", 4, 56)
trial("index_reborrow_through_ref", 4, 58)
trial("index_assign_through_ref", 4, 5)
trial("known_bugs/1123_self_reslice", 3, 20)
trial("return_elem_reborrow", 7, 16)
trial("combos/nll_conditional_return_of_borrow_works_via_re_index", 3, 45)
trial("fubatch1_loop_exit_lines", 4, 23)
trial("fubatch1_loop_exit_lines", 4, 26)
trial("fubatch1_loop_exit_lines", 3, 26)
trial("element_write_in_arm", 3, 104)
trial("loop_var_name_reuse", 3, 19)
trial("nfix1_neon_p40_argument_owner", 4, 32)
trial("crfix2_twophase_index", 3, 15)
summary()
