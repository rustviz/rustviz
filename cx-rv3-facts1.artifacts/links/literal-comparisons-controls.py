"""Lose the matching test, its incoming reference or the path to a later test."""
from observe_case import Trial, only, replace, summary
from rv3_link_literal_comparisons import call, comparison, literal_comparisons, proofs, receiver


def check(f, o, n):
    t = Trial(literal_comparisons, f, o, n)
    b, d = t.b, t.d
    ids, cites, via, uses = only(p for p in proofs(b) if p[0][0] == n)
    assert tuple(ids) == t.claim[0] and len(ids) == 1+2*len(uses)
    c = call(b, n)
    q, i, j = receiver(b, c)
    pos, *refs = only(cites)
    m = d.marks[pos]
    t.detach(0)
    t.reject([(d.marks, pos, replace(m, role="title"))], "role")
    t.reject([(d.marks, pos, replace(m, end=99999))], "extent")
    t.reject([(d.marks, pos, replace(m, symbols=("other", "")))], "wrong glyph")
    t.reject([(d.marks, pos, replace(m, endpoints=("missing", None)))], "endpoint")
    t.reject([(d.tokens, m.handle, d.tokens[m.handle]-{c.written[6:8]})], "function token")
    span = c.argument(0)[:2]
    h = only(h for h, points in d.tokens.items() if span in points)
    t.reject([(d.tokens, h, d.tokens[h]-{span})], "receiver token")
    for style, (k, width) in enumerate(refs):
        for head, word in b.by_target[pos].words[style][k:k+width]:
            for label, text in [("word", head+"Changed."), ("path", "On this path, "+word),
                                ("duplicate", (head+word+" ")*2)]:
                words = list(m.words)
                words[style] = words[style].replace(head+word, text)
                t.reject([(d.marks, pos, replace(m, words=words))], label+" "+str(style))
    for prop in ("use", "leg", "argument", "application", "definition"):
        t.reject([(d.hir, prop, [])], "absent "+prop)
        t.reject([(d.hir, prop, d.hir[prop]*2)], "duplicate "+prop)
    t.change(q, "kind", "Mut { kind: Default }")
    t.change(i, "op", "Use")
    t.change(j, "move_out", [])
    t.change(n, "callee", "other::as_str")
    t.change(n, "type", "Other")
    t.change(n, "arity", 2)
    for issue in uses:
        a, r, eq, switch, yes = comparison(b, n, issue)
        t.change(issue, "kind", "Mut { kind: Default }")
        t.change(issue, "place", dict(b.events[issue]["place"], projection=[]))
        table = b.raw["inferred" if b.events[issue]["loan"] is None else "indexed"]
        t.reject([(table, str(b.events[issue]["region"]), "{}")], "region outside comparison")
        t.change(a, "op", "Use")
        t.change(a, "type", "Other")
        t.change(r, "ordinal", 2)
        t.change(r, "copy_type", False)
        t.change(r, "move_out", [1])
        t.change(eq, "callee", "other::eq")
        t.change(eq, "type", "Other")
        t.change(switch, "move_out", [])
        t.change(switch, "op", "Call")
        block = b.blocks[b.events[eq]["at"][0]]
        t.reject([(block, "call_source", "Normal")], "ordinary call")
        switch_block = b.blocks[b.events[switch]["at"][0]]
        t.reject([(switch_block, "tested", b.events[n]["place"])], "other test")
    if len(uses) == 2:
        t.reject([(d.hir, "or_part", [])], "missing alternatives")
        t.reject([(d.hir, "or_part", d.hir["or_part"]*2)], "duplicate alternatives")
        first = comparison(b, n, uses[0])[3]
        edge = b.blocks[b.events[first]["at"][0]]
        t.reject([(edge, "switch", [["1", edge["switch"][0][1]]])], "true to next test")


check("crfix2_strlit_arm", 4, 3)
check("crfix2_strlit_arm_ref", 3, 3)
check("geometry_1907/rv3_1907_2711_11_line_through_fork", 9, 3)
check("known_bugs/1578_match_scrutinee_ref_repointed", 6, 21)
check("known_bugs/1686_match_unused_ref", 3, 10)
check("edition2024/progen_1906_1127_46_invalid_state", 6, 96)
check("edition2024/rv3_1969_00283", 15, 150)
check("combos/nested_match_inside_guard_expr", 3, 35)
summary()
