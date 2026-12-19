"""Prove the exact reborrow and its real, possibly staged, destination."""
from dataclasses import replace

from observe_case import Trial, only, summary
from rv3_link_call_refs import call_refs, returned, transfer


def inspect(f, owner, index):
    x = Trial(call_refs, f, owner, index)
    b = x.b
    i = x.claim[0][0]
    c, n, a = returned(b, i)
    put, sent = transfer(b, c, a)
    q = b.events[n]
    w = b.events[put]
    target = x.claim[1][0][0]
    m = x.d.marks[target]
    x.detach(0)
    for edit in (dict(role="title"), dict(end=m.line+1), dict(symbols=("other", m.symbols[1])),
                 dict(symbols=(m.symbols[0], "other")), dict(endpoints=("wrong", m.endpoints[1]))):
        x.reject([(x.d.marks, target, replace(m, **edit))], next(iter(edit)))
    x.wording("reborrow", "move")
    x.wording("’s result", "’s argument")
    x.reject([(x.d.hir, "application", [])], "missing expression")
    x.reject([(x.d.hir, "application", x.d.hir["application"]*2)], "ambiguous expression")
    other = list(c.written)
    other[4] += 999
    x.reject([(x.d.hir, "application", [*x.d.hir["application"], tuple(other)])], "competing body")
    x.reject([(c.block, "call_source", "OverloadedOperator")], "overload")
    x.reject([(c.block, "targets", [])], "no normal edge")
    x.change(i, "type", "wrong")
    x.change(i, "callee", "other")
    x.change(i, "arity", b.events[i]["arity"]+1)
    x.change(i, "place", q["store"])
    x.change(n, "store", b.events[i]["place"])
    x.change(n, "place", b.events[i]["place"])
    x.change(a, "auto_ref", False)
    x.change(a, "type", "wrong")
    x.change(a, "op", "Use")
    x.reject([(b.site(n), "callsite", [0, 1])], "wrong reborrow site")
    if q["loan"] is None:
        x.reject([(x.raw["inferred"], str(q["region"]), "{}")], "empty inference")
    else:
        x.reject([(x.raw["indexed"], str(q["region"]), "{}")], "empty region")
        x.reject([(x.raw["loans"][q["loan"]], "kind", "Shared")], "wrong loan kind")
    if sent:
        x.change(sent[0], "move_out", [])
        x.change(sent[0], "ordinal", 1)
        x.change(sent[0], "place", b.events[i]["place"])
        x.change(put, "constant", True)
        x.change(put, "type", "wrong")
        x.reject([(x.d.hir, "operation", [])], "missing assignment")
        x.reject([(x.d.hir, "use", [])], "lost LHS resolution")
        if w["fields"]:
            x.reject([(x.d.hir, "field", [])], "lost field")
            x.change(put, "fields", ["wrong"])
            x.change(put, "place", w["place"] | {"projection": [{"field": 999}]})
    elif not w["place"]["local"]:
        x.reject([(x.d.hir, "body", [])], "lost return body")
        x.reject([(b.v[0], "ty", "wrong")], "return type")
    else:
        x.reject([(x.d.hir, "initializer", [])], "lost let")
        assert a not in x.claim[0]
    return x


inspect("rv3_return_provenance", 9, 7).wording("identity", "other")
inspect("identity_by_mir_local", 4, 17).wording("return value", "argument")
inspect("combos/nll_conditional_return_of_borrow_works_via_re_index", 3, 87).wording("None arm", "Some arm")
inspect("combos/enum_method_downgrade_keeps_mut_borrow", 10, 38).wording("Text arm", "Empty arm")
inspect("alias_d_capture", 8, 74).wording("h.r", "h.s")
inspect("known_bugs/1625_repoint_live_reborrow", 5, 21).wording("cursor", "other")
inspect("rv3_1969_review", 12, 44).wording("h.1", "h.0")
inspect("edition2024/chain_assigns_call_ref_1068", 4, 47).wording("Some arm", "None arm")
inspect("borrow_through_chain_1266", 3, 25).wording("xw", "rw")
inspect("branch_call_ref_match", 4, 13).wording("L10", "L9")
inspect("combos/ret_ref_extracted_from_struct_borrows_original_lender", 9, 26).wording("L17", "L19")
inspect("known_bugs/1627_closure_captures_review", 10, 6).wording("Box::leak", "drop")
summary()
