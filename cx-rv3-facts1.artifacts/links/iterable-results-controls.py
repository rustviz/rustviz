"""From the written operand, through IntoIterator, into this loop's next."""
from observe_case import Trial, only, replace, summary
from rv3_link_iterable_results import call, iterable_results, loop, sole, using


def check(f, o, n):
    t = Trial(iterable_results, f, o, n)
    b = t.b
    data = only(x for i in b.kind["CallResult"] if (x := loop(b, i))
                and (x[0].result == n or sole(b, n) in x[0].args.values()))
    c, j, (k, sent, w, borrow, ref, res, receiver, arg, nxt) = data
    seen = set()
    for x, (target, *bounds) in enumerate(t.claim[1]):
        m = b.d.marks[target]
        if target not in seen:
            seen.add(target)
            t.detach(x)
            for key, val in (("role", "title"), ("symbols", ("other", "")), ("end", m.end + 1)):
                t.reject([(b.d.marks, target, replace(m, **{key: val}))], key)
            if m.role == "fn":
                t.reject([(b.d.tokens, m.handle, b.d.tokens[m.handle] - {c.written[6:8]})], "token")
                if m.endpoints[0]:
                    t.reject([(b.d.hir, "use", [])], "named input")
                    d = b.definition(c.args[len(c.args)])
                    t.change(using(b, d), "place", dict(local=0, projection=[]))
        for style, (start, width) in enumerate(bounds):
            assert width == 1
            cue, text = b.by_target[target].words[style][start]
            words = list(m.words)
            words[style] = words[style].replace(cue + text, "Other event.")
            t.reject([(b.d.marks, target, replace(m, words=words))], "sentence " + str(style))
    t.reject([(b.d.hir, "cycle", [])], "cycle")
    t.reject([(b.d.hir, "argument", [])], "written argument")
    t.reject([(b.d.hir, "application", [])], "application")
    t.reject([(b.site(k), "callsite", [0, 1])], "for span")
    t.reject([(b.site(k), "lowering", [])], "loop lowering")
    t.reject([(call(b, k).block, "lang", "other")], "language item")
    t.reject([(call(b, k).block, "arguments", [])], "for operand")
    t.reject([(call(b, nxt).block, "lang", "other")], "next item")
    for i in t.claim[0]:
        e = b.events[i]
        if e["k"] == "Move":
            t.change(i, "ordinal", 0)
            t.change(i, "move_out", [])
            t.change(i, "copy_type", True)
            t.change(i, "type", "Other")
        else:
            t.change(i, "successor", [0, 0])
            t.change(i, "callee", "other")
            t.reject([(call(b, i).block, "call_source", "OverloadedOperator")], "implicit producer")
    t.change(c.result, "type", "Other")
    t.change(k, "callee", "other")
    t.change(k, "successor", [0, 0])
    t.change(sent, "type", "Other")
    t.change(sent, "move_out", [])
    t.change(w, "op", "Ref")
    t.change(w, "type", "Other")
    t.change(borrow, "place", dict(local=0, projection=[]))
    t.change(ref, "auto_ref", False)
    t.change(res, "place", dict(local=0, projection=[]))
    t.change(receiver, "auto_ref", False)
    t.change(arg, "ordinal", 0)
    t.change(nxt, "callee", "other")
    loan = only(q for q in b.raw["loans"] if q["loan"] == b.events[res]["loan"])
    t.reject([(loan, "activate", [0, 0])], "activation point")
    return t


check("chain_writes_1082", 4, 15).wording("argument 2", "argument 1", 1)
check("chain_writes_1082", 5, 14)
check("mut_ref_moved_into_loop_1365", 3, 23).wording("zip", "chain", 0)
check("mut_ref_moved_into_loop_1365", 6, 18)
check("ref_into_adapter_1076", 3, 14)
check("ref_into_adapter_1076", 4, 23)
check("ref_into_adapter_1076", 5, 23)
check("ref_into_adapter_1076", 6, 94)
check("field_borrow_through_ref_1073", 7, 12)
check("field_borrow_through_ref_1073", 8, 19)
check("for_consumed_ref_elems_1519", 3, 104)
check("for_element_move_forms", 4, 158)
check("for_ref_holder_1389", 3, 329)
check("rv3_iterator_item_1972", 4, 124)
check("rv3_review_value_arguments", 15, 8)
check("p4_iterator_review", 13, 70)
check("closure_field_capture_through_ref_1093", 12, 27)
check("combos/labeled_loop_break_drops_inner_refcell_guard_before_outer_mut", 4, 71)
summary()
