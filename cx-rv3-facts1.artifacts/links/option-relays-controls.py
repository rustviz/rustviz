"""Vector adjustments, exact option use, result provenance and unwrap arrow."""
from observe_case import Trial, only, replace, summary
from rv3_link_call_refs import returned
from rv3_link_option_relays import chain, option_relays


def check(f, o, i):
    t = Trial(option_relays, f, o, i)
    b, d = t.b, t.d
    q, c, outer, n, via = only(info for z in b.kind["CallResult"]
                                    if (info := chain(b, z)) and info[1].result == i)
    ids, refs, why = t.claim
    assert ids == ((i, n) if len(refs) == 2 else (i, n, outer.result))
    for r, (pos, *spans) in enumerate(refs):
        m = d.marks[pos]
        if r == 0 or refs[r-1][0] != pos:
            t.detach(r)
            for field, value in [("role", "title"), ("end", 999), ("symbols", ("other", "else"))]:
                t.reject([(d.marks, pos, replace(m, **{field: value}))], field)
        for style, (start, size) in enumerate(spans):
            assert size == 1
            head, clause = b.by_target[pos].words[style][start]
            words = list(m.words)
            words[style] = words[style].replace(head+clause, "Something else.")
            t.reject([(d.marks, pos, replace(m, words=words))], "word "+str(style))
            if head:
                words[style] = m.words[style].replace(head, "When unknown, ")
                t.reject([(d.marks, pos, replace(m, words=words))], "path "+str(style))
    t.change(q.first, "kind", "Mut { kind: Default }")
    t.change(q.moved, "move_out", [])
    t.change(q.result, "type", "Other")
    t.change(q.result, "callee", "other")
    t.change(via[-3], "place", dict(local=1, projection=[]))
    t.change(via[-2], "auto_ref", False)
    t.change(via[-1], "copy_type", False)
    t.change(i, "type", "Other")
    t.change(i, "successor", [0, 0])
    t.change(i, "callee", "Other")
    t.change(n, "ordinal", 9)
    t.change(n, "move_out", [])
    t.change(n, "copy_type", False)
    t.change(n, "type", "Other")
    t.change(outer.result, "callee", "other")
    t.reject([(d.hir, "argument", [])], "receiver")
    t.reject([(d.hir, "application", d.hir["application"]+[c.written])], "ambiguous invocation")
    t.reject([(outer.block, "arguments", [b.site(q.first)])], "operand span")
    if len(refs) == 2:
        m = d.marks[refs[0][0]]
        t.reject([(d.tokens, m.handle, d.tokens[m.handle]-{outer.written[6:8]})], "glyph")
        call, loan, store = returned(b, outer.result)
        t.change(loan, "kind", "Mut { kind: Default }")
        t.change(store, "auto_ref", False)
        t.change(outer.result, "type", "Other")
    else:
        t.reject([(d.hir, "leg", [])], "branch")
        t.reject([(d.hir, "initializer", [])], "declaration")
        t.change(outer.result, "place", dict(local=0, projection=[]))
        t.change(outer.result, "type", "Other")


check("branch_call_ref_method", 3, 33)
check("edition2024/progen_1906_1127_01_copied_parameter", 6, 212)
check("edition2024/progen_1906_1127_45_event_on_dead_column", 5, 102)
check("edition2024/progen_1906_1127_47_invalid_state", 5, 33)
check("geometry_1907/rv3_1907_1127_19_arrow_along_leg", 3, 73)
check("return_call_reborrow", 4, 9)
summary()
