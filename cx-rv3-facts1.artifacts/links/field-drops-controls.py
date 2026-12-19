"""Consuming a field of an argument with a surviving or a lost sibling."""
from observe_case import Trial, only, replace, summary
from rv3_link_field_drops import field_drops


def check(name, owner, n, opposite=None, prior=None):
    trial = Trial(field_drops, name, owner, n)
    b, d = trial.b, trial.d
    (q, stage, j), hits, _ = trial.claim
    assert q == n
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
    support = b.placements[only(b.reasons[n])]["via"]
    origin = only(p for p in support if b.events[p]["k"] == "Parameter")
    result = support[0]
    assert b.events[result]["k"] == "CallResult"
    trial.change(origin, "place", dict(local=0, projection=[]))
    trial.change(result, "callee", "other")
    trial.change(result, "arity", 2)
    trial.change(result, "unit", False)
    for event in (n, j):
        trial.change(event, "move_out", [])
        trial.change(event, "ordinal", 4)
        trial.change(event, "copy_type", True)
        trial.change(event, "type", "T")
    trial.change(stage, "op", "Cast")
    trial.change(stage, "type", "T")
    trial.change(stage, "unsize_slice", True)
    trial.change(j, "op", "Use")
    p = b.events[n]["place"]["projection"][0]["field"]
    trial.change(n, "place", dict(local=l, projection=[dict(field=1 - p)]))
    trial.change(n, "fields", [d.members[key][(1 - p,)]])
    for what in ("application", "argument", "use", "field"):
        trial.reject([(d.hir, what, [])], what)
    trial.reject([(d.members, key, {(0,): d.members[key][(1,)], (1,): d.members[key][(0,)]})], "members")
    use = only(h for h in d.hir["field"] if h[4] == owner and list(h[:2]) == b.site(n)["span"])
    trial.reject([(d.tokens, source, d.tokens[source] - {(use[7] + 1, use[1])})], "field token")
    parent = d.marks[hits[-1][0]].handle
    trial.reject([(d.tokens, parent, d.tokens[parent] - {use[6:8]})], "parent token")
    if opposite is not None:
        assert opposite in support
        trial.change(opposite, "move_out", [])
        trial.change(opposite, "place", b.events[n]["place"])
        guard = only(i for i in support if b.events[i].get("constant"))
        trial.change(guard, "bool", not b.events[guard]["bool"])
        trial.change(guard, "constant", False)
    if prior is not None:
        assert prior in support
        trial.change(prior, "move_out", [])
        trial.change(prior, "place", b.events[n]["place"])
        trial.reject([(d.hir, "leg", [])], "match arm")


a = "issue_1909_review_drop"
b = "rv3_issues/1773_fn_starts_on_previous_fn_end"
c = "struct_last_field_moved_in_arms_1541"
check(a, 4, 4, opposite=9)
check(a, 5, 9, opposite=4)
check(a, 5, 13, opposite=4)
check(b, 6, 2)
check(b, 7, 2)
check(c, 11, 6, prior=3)
check(c, 11, 10, prior=3)
check("known_bugs/1595_struct_arm_parts_moved", 49, 17)
summary()
