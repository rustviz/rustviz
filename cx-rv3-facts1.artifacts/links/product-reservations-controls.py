"""A mutable loan starts with reservation. Its operand activates it."""
from observe_case import Trial, only, replace, summary
from rv3_link_product_reservations import application, entry, product_reservations, sole


def check(f, o, i):
    t = Trial(product_reservations, f, o, i)
    b = t.b
    j, k, n, a = entry(b, i)
    kind, via, fn = application(b, a, n, i)
    assert t.claim[0][:4] == (i, j, k, n)
    q = b.events[i]
    d = b.d
    seen = set()
    for pos, (target, *spans) in enumerate(t.claim[1]):
        m = d.marks[target]
        if target not in seen:
            t.detach(pos)
            seen.add(target)
            for key, val in [("role", "title"), ("handle", "absent"), ("end", 9999),
                             ("endpoints", (m.handle, "other"))]:
                t.reject([(d.marks, target, replace(m, **{key: val}))], key)
        for style, (start, count) in enumerate(spans):
            assert count == 1
            cue, text = b.by_target[target].words[style][start]
            words = list(m.words)
            words[style] = words[style].replace(cue + text, "Some other value.")
            t.reject([(d.marks, target, replace(m, words=words))], "sentence " + str(style))
    h = d.marks[t.claim[1][0][0]].handle
    t.reject([(d.tokens, h, d.tokens[h] - {tuple(b.site(i)["span"])})], "receiver token")
    t.reject([(d.hir, "use", [])], "wrong definition")
    t.reject([(b.site(i), "callsite", [1, 2])], "source expression")
    t.reject([(b.site(a), "callsite", [1, 2])], "constructor")
    t.reject([(b.raw["loans"][q["loan"]], "activate", [0, 0])], "activation")
    t.reject([(b.raw["loans"][q["loan"]], "place", q["store"])], "loan place")
    t.reject([(b.raw["indexed"], str(q["region"]), "")], "region")
    t.change(i, "kind", "Shared")
    t.change(i, "store", q["place"])
    t.change(j, "auto_ref", False)
    t.change(k, "place", q["store"])
    t.change(n, "ordinal", 1)
    t.change(n, "type", "Other")
    t.change(n, "copy_type", True)
    t.change(n, "move_out", [])
    t.change(n, "place", q["place"])
    t.change(a, "type", "Other")
    agg = b.events[a]["aggregate"]
    t.change(a, "aggregate", dict(agg, arity=agg["arity"] + 1))
    t.change(a, "aggregate", dict(agg, constants=[0]))
    t.reject([(d.hir, "argument", [])], "written position")
    t.reject([(d.hir, "application", [])], "written application")
    if kind == "Some":
        s = sole(b, a)
        w = only(b.peers(b.events[s]["at"], "Assignment"))
        assert t.claim[0][4:] == ((a, s) if b.events[w]["place"]["projection"] else (a, s, w))
        t.change(a, "aggregate", dict(agg, variant=0))
        t.change(a, "aggregate", dict(agg, name="None"))
        t.change(s, "move_out", [])
        t.change(s, "type", "Other")
        t.change(w, "place", q["store"])
        t.change(w, "type", "Other")
        t.change(w, "repr", dict(b.events[w]["repr"], glue=True))
        t.reject([(d.hir, "operation", [])], "destination")
        t.wording("Some payload", "None payload", len(t.claim[1]) - 1)
        if b.rows[w]["line"] != b.rows[i]["line"]:
            t.reject([(d.hir, "block", [])], "assignment block")
        if b.d.marks[t.claim[1][0][0]].lane:
            t.wording("starts_with", "ends_with", 0)
    elif fn:
        assert len(t.claim[0]) == 4 and len(t.claim[1]) == 8
        s, u, v, r, result, end = via
        assert result == fn.result and s == sole(b, a)
        t.change(s, "ordinal", 1)
        t.change(s, "move_out", [])
        t.change(r, "move_out", [])
        t.change(v, "op", "Other")
        t.change(result, "callable", "FnMut")
        t.change(result, "callee", "other")
        t.change(end, "successor", [1, 99])
        t.wording("argument 1", "argument 2", 1)
    else:
        assert b.rows[i]["line"] != b.rows[k]["line"]
        t.change(a, "aggregate", dict(agg, fields=["1", "0"]))
        t.wording("new value needs", "new value returns", 0)


check("aggregate_operand_loans_1657", 24, 4)
check("assign_block_reborrow_1486", 5, 11)
check("borrow_wording_review_1909", 31, 3)
check("closure_call_mutref_var", 3, 7)
check("rtfix1_rt18_iter_mut_break_keep_ref", 3, 78)
check("rv3_call_relationships", 15, 5)
check("rv3_issues/1706_reborrow_stored_in_holder", 6, 3)
summary()
