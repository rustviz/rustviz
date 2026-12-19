"""Check attachment, receipt order, formal, argument position and reborrow."""
from observe_case import Trial, only, replace, summary
from rv3_link_method_relays import incoming, method_relays, pair, route


def check(f, o, i):
    t = Trial(method_relays, f, o, i)
    b, d = t.b, t.d
    c, outer, (j, a, n) = route(b, i)
    claims, refs, _ = t.claim
    assert claims == (i,) and len(refs) in (1, 2)
    l, ids, token, label, prefix = only(data for pos in c.args if pos
                                       and (data := incoming(b, c, pos)) and pair(b, c, outer, data))
    for r, (pos, *spans) in enumerate(refs):
        t.detach(r)
        m = d.marks[pos]
        for field, value in [("role", "title"), ("end", 999), ("symbols", ("other", "other"))]:
            t.reject([(d.marks, pos, replace(m, **{field: value}))], field)
        for style, (start, width) in enumerate(spans):
            assert width == 2
            seq = b.by_target[pos].words[style][start:start+2]
            for head, text in seq:
                words = list(m.words)
                words[style] = words[style].replace(head+text, "Different.")
                t.reject([(d.marks, pos, replace(m, words=words))], "clause "+str(style))
            words = list(m.words)
            words[style] = " ".join(h+s for h, s in reversed(seq))
            t.reject([(d.marks, pos, replace(m, words=words))], "order "+str(style))
    key = m.binding
    definition = key.start, key.stop
    for span in (token, definition):
        t.reject([(d.tokens, m.handle, d.tokens[m.handle]-{span})], "token")
    t.reject([(d.by_definition, (o, *definition), None)], "binding")
    t.reject([(d.hir, "use", [])], "resolved use")
    t.reject([(d.hir, "argument", [])], "argument")
    for invocation in (c, outer):
        t.reject([(invocation.block, "call_source", "Other")], "call source")
        t.reject([(invocation.block, "callee", "other")], "callee")
        t.reject([(d.hir, "application", d.hir["application"]+[invocation.written])], "same row twice")
        t.change(invocation.result, "callee", "Other")
    t.change(i, "successor", [0, 0])
    t.change(i, "type", "Other")
    t.change(i, "unsize_slice", True)
    t.change(j, "place", dict(local=l, projection=[]))
    t.change(j, "kind", "Mut { kind: Default }")
    t.reject([(b.raw["inferred"], str(b.events[j]["region"]), "{}")], "region")
    t.change(a, "auto_ref", False)
    t.change(a, "type", "Other")
    t.change(n, "ordinal", 9)
    t.change(n, "copy_type", False)
    t.change(n, "move_out", [])
    t.change(ids[0], "kind", "Mut { kind: Default }")
    t.change(ids[-1], "ordinal", 9)
    t.change(ids[-1], "move_out", [])
    if prefix == "&":
        t.reject([(d.hir, "address", [])], "explicit address")
        t.change(ids[2], "place", dict(local=l, projection=[]))
    if c.written[-1] == "call":
        raw = only(v for v in d.bodies.values() if v["name"] == c.block["callee"])
        t.reject([(raw["vars"][b.events[ids[-1]]["ordinal"]], "immutable_ref", False)], "formal")


check("arm_local_lender_outer_holder_1498", 3, 21)
check("arm_local_lender_outer_holder_1498", 5, 25)
check("arm_local_lender_outer_holder_1498", 6, 17)
check("borrow_through_chain_1266", 3, 42)
check("downgraded_ref_into_holder_1570", 5, 19)
check("holder_occupancy_q_occ", 5, 37)
check("known_bugs/1823_shared_ref_of_mut_hedge", 11, 346)
check("method_call_in_unnamed_receiver_arg", 7, 52)
check("rv3_issues/1732_choose_id_two_lenders", 6, 42)
check("stored_inputs_1888", 7, 45)
summary()
