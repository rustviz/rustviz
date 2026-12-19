"""Earlier pattern and both levels of the subsequent field restriction."""
from observe_case import Trial, only, replace, summary
from rv3_link_inner_losses import inner_losses


def check(name, owner, n):
    trial = Trial(inner_losses, name, owner, n)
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
    wrong = dict(local=l, projection=[dict(field=1)])
    trial.change(n, "place", wrong)
    trial.change(n, "place", dict(local=l, projection=[dict(field=2), "deref"]))
    trial.change(n, "fields", ["z"])
    for what in ("application", "argument", "use", "field", "initializer", "binding"):
        trial.reject([(d.hir, what, [])], what)
    trial.reject([(d.members, key, {(0,): "q", (1,): "a", (2,): "z"})], "member table")
    use = only(h for h in d.hir["field"] if h[4] == owner and h[1] == b.site(n)["span"][1])
    trial.reject([(d.tokens, source, d.tokens[source] - {(use[7] + 1, use[1])})], "field token")
    root = d.marks[hits[-1][0]].handle
    trial.reject([(d.tokens, root, d.tokens[root] - {use[6:8]})], "parent token")
    prior = only(h for h in support if b.events[h]["k"] == "Move")
    assigned = only(h for h in support if b.events[h]["k"] == "Assignment")
    trial.change(prior, "fields", ["z"])
    trial.change(prior, "move_out", [])
    trial.change(prior, "copy_type", True)
    trial.change(prior, "op", "Call")
    trial.change(assigned, "op", "Cast")
    trial.change(assigned, "type", "T")
    prefix, step = b.events[prior]["place"]["projection"]
    for prop, value in [("min_length", 1), ("offset", 1), ("from_end", True)]:
        index = dict(step["constant_index"], **{prop: value})
        trial.change(prior, "place", dict(local=l, projection=[prefix, dict(constant_index=index)]))
    trial.change(prior, "place", dict(local=l, projection=[dict(field=2), step]))
    for h in (use, only(h for h in d.hir["field"] if h[4] == owner
                        and h[2] == b.rows[prior]["line"] and h[-1] == "a")):
        trial.reject([(d.hir, "field", [f for f in d.hir["field"] if f != h])], "earlier or later field")


a = "known_bugs/1711_struct_inner_moves"
for args in [(a, 8, 4), (a, 9, 8), (a, 10, 5), (a, 11, 5),
             ("rv3_issues/1711_struct_array_elem_and_box_content_moved", 8, 4),
             ("rv3_table_titles_1848", 20, 4)]:
    check(*args)
summary()
