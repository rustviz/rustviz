"""Verify each supplier separately from the replacement it feeds."""
from observe_case import Trial, only, replace, summary
from rv3_link_index_replacements import index_replacements, supplier, trace


def check(f, o, i):
    t = Trial(index_replacements, f, o, i)
    b, d = t.b, t.d
    mv, *calls = t.claim[0]
    n, a, w = only(ids for ids, refs, _ in b.conclusions if refs == t.claim[1] and len(ids) == 3)
    q, l, ids, via = trace(b, n)
    drop, runtime, tmp, maker, end, *_ = via
    origin, dest, result, chain = supplier(b, maker, q.text)
    assert calls == result and mv == tmp
    for j, (pos, *spans) in enumerate(t.claim[1]):
        t.detach(j)
        t.wording(origin, "value moved from other", j)
        t.wording(dest, "other[9]", j)
        mark = d.marks[pos]
        t.reject([(d.marks, pos, replace(mark, role="title"))], "wrong role")
        for style, (first, width) in enumerate(spans):
            seq = b.by_target[pos].words[style]
            head, words = seq[first]
            assert width in (4, 5) and dest in words and origin in words
            phrase = head + words
            for label, changed in [("duplicate", phrase+" "+phrase),
                                   ("cue", "On this path, "+words), ("remove", "")]:
                text = list(mark.words)
                text[style] = text[style].replace(phrase, changed)
                t.reject([(d.marks, pos, replace(mark, words=text))], label+" "+str(style))
    t.wording("before", "after")
    t.wording("old element", "new element")
    t.change(drop, "replace", False)
    node = only(x for x in t.raw["runtime"] if dict(x, k="RuntimeDrop") == b.events[runtime])
    t.reject([(node, "glue", False)], "runtime glue")
    t.change(mv, "move_out", [])
    t.change(q.stage, "auto_ref", False)
    t.change(maker, "place", b.events[a]["place"])
    t.change(end, "successor", b.events[n]["successor"])
    t.change(maker, "type", "Other")
    if calls:
        t.change(maker, "arity", 7)
        t.change(maker, "callee", "other::from")
        t.wording("String::from", "String::new")
        for k in ("literal", "argument", "application"):
            t.reject([(d.hir, k, [])], "no "+k)
            t.reject([(d.hir, k, d.hir[k]*2)], "duplicate "+k)
    else:
        read, *field = chain
        t.change(read, "move_out", [])
        t.change(read, "ordinal", 3)
        t.change(read, "copy_type", True)
        t.change(read, "place", b.events[mv]["place"])
        use = only(u for u in d.hir["use"] if u[4] == o and list(u[:2]) == b.site(read)["span"])
        h = only(h for h, spans in d.tokens.items() if {use[:2], use[5:7]} <= spans)
        for span in (use[:2], use[5:7]):
            t.reject([(d.tokens, h, d.tokens[h]-{span})], "code link")
        for k in ("definition", "use"):
            t.reject([(d.hir, k, [])], "no "+k)
            t.reject([(d.hir, k, d.hir[k]*2)], "duplicate "+k)
        if field:
            stage, into = field
            t.change(into, "move_out", [])
            t.change(maker, "aggregate", dict(b.events[maker]["aggregate"], fields=["id"]))
            t.change(stage, "type", "Other")
            t.reject([(d.hir, "member_expr", [])], "no member")
            t.wording(".name", ".id")


check("assign_unmodelled_place", 8, 53)
check("copy_write_contract_1966", 6, 54)
check("edition2024/rv3_1969_00002", 5, 179)
for i in (85, 132, 149):
    check("element_write_in_arm", 3, i)
for i in (88, 95, 293):
    check("index_assign", 5, i)
check("index_assign_through_ref", 4, 14)
check("index_assign_through_ref", 5, 40)
for i in (111, 121):
    check("known_bugs/1642_projected_branch_writes", 5, i)
check("known_bugs/1686_pattern_else_lender", 3, 67)
check("struct_literal_moves_1143", 35, 27)
summary()
