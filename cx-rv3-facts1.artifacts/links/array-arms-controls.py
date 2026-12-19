"""Array pattern elements, their successful bindings and the selected branch."""
from observe_case import Trial, only, replace, summary
from rv3_link_array_arms import array_arms, position, syntax, using
from rv3_paths import outcomes


def check(name, owner, n):
    trial = Trial(array_arms, name, owner, n)
    b, d = trial.b, trial.d
    ids, hits, _ = trial.claim
    assert n == ids[0]
    l = b.events[n]["place"]["local"]
    arrow = d.marks[hits[0][0]]
    source = arrow.endpoints[0]
    key = b.binding(arrow, source)
    for h, (pos, *bounds) in enumerate(hits):
        trial.detach(h)
        m = d.marks[pos]
        for prop, value in [("end", 9999), ("role", "title"), ("symbols", ("wrong", "other")),
                            ("endpoints", ("missing", None))]:
            trial.reject([(d.marks, pos, replace(m, **{prop: value}))], prop)
        for style, (start, width) in enumerate(bounds):
            for cue, text in b.by_target[pos].words[style][start:start + width]:
                for token, word, why in [(text, "Another value.", "words"), (cue, "On this path, ", "path")]:
                    if token:
                        words = list(m.words)
                        words[style] = words[style].replace(token, word)
                        trial.reject([(d.marks, pos, replace(m, words=words))], why + str(style))
            words = list(m.words)
            words[style] = "On this path, " + words[style]
            trial.reject([(d.marks, pos, replace(m, words=words))], "condition " + str(style))
    w = only(w for w in b.peers(b.events[n]["at"], "Assignment") if using(b, w) == n)
    info = position(b, n, w)
    init, positions, guard = syntax(b, n, w, info)
    assert len(positions) in (1, 2)
    target = arrow.endpoints[1]
    span = tuple(b.site(w)["span"])
    trial.reject([(d.tokens, target, d.tokens[target] - {span})], "binding token")
    root = only(h for h, col in d.columns.items() if col == key.name and b.binding(arrow, h) == key)
    trial.reject([(d.tokens, root, d.tokens[root] - {(key.start, key.stop)})], "root token")
    for what in ("use", "binding"):
        trial.reject([(d.hir, what, [])], what)
    trial.change(n, "move_out", [])
    trial.change(n, "copy_type", True)
    trial.change(n, "ordinal", 2)
    trial.change(n, "type", "T")
    trial.change(w, "type", "T")
    trial.change(w, "op", "Cast")
    trial.change(w, "unsize_slice", True)
    q = b.events[n]["place"]["projection"][-1]["constant_index"]
    for prop, value in [("offset", 1 - q["offset"] if q["offset"] <= 1 else 0),
                        ("min_length", q["min_length"] + 1), ("from_end", True)]:
        updated = dict(q, **{prop: value})
        trial.change(n, "place", dict(local=l, projection=[*info[1], dict(constant_index=updated)]))
    if info[2]:
        trial.change(n, "fields", ["other"])
        trial.reject([(d.hir, "field", [])], "member")
    if info[1]:
        trial.change(n, "place", dict(local=l, projection=[dict(constant_index=q)]))
    support = b.placements[only(b.reasons[n])]["via"]
    for other in support:
        if b.events[other]["k"] == "Move" and b.events[other]["place"]["local"] == l:
            trial.change(other, "move_out", [])
            trial.change(other, "place", b.events[n]["place"])
    if guard:
        trial.reject([(d.hir, "guard", [])], "guard")
        trial.change(guard[1], "type", "T")
        trial.change(guard[2], "op", "Use")
        if len(guard) > 3:
            trial.change(guard[4], "kind", "Mut")
            trial.change(guard[4], "place", dict(local=l, projection=[]))
    for case in outcomes(b, b.events[n]["at"][0]):
        trial.reject([(b.blocks[case[2]], "switch", [])], "selected edge")
    pat = info[-1]
    if any(h[4] == owner and h[10:12] == pat for h in d.hir["initializer"]):
        trial.reject([(d.hir, "initializer", [])], "initializer")
    else:
        trial.reject([(d.hir, "leg", [])], "arm")
        if any(h[4] == owner and h[6:8] == pat for h in d.hir["test"]):
            trial.reject([(d.hir, "test", [])], "if let")
        else:
            trial.reject([(d.hir, "match", [])], "match")


a = "combos/guard_with_slice_pattern_array_move"
b = "d2_projected_drop_outcomes"
c = "slice_pattern_arms_1144"
d = "slice_patterns_all_elems_1302"
for args in [
    (a, 3, 2), (a, 3, 39), (a, 3, 41),
    ("combos/slice_pat_vs_struct_reinit_impossibility", 3, 2),
    (b, 16, 12), (b, 16, 21),
    ("edition2024/assignment_replacements_p4", 15, 25),
    ("edition2024/assignment_review_p4", 13, 6),
    ("known_bugs/1711_struct_inner_move_chain", 10, 3),
    ("known_bugs/1711_struct_inner_moves", 9, 6),
    ("scope_drop_review", 7, 8),
    ("slice_elem_moves_1285", 6, 12),
    (c, 3, 10), (c, 4, 8), (c, 5, 13),
    (d, 5, 11), (d, 7, 14), (d, 8, 33),
]:
    check(*args)
summary()
