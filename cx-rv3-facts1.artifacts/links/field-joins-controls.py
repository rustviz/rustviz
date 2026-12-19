"""Change either input to the join, the field, the receiver or the transfer."""
from observe_case import Trial, only, replace, summary
from rv3_link_field_joins import call, field_joins, route, sole, using


def check(file, o, n):
    t = Trial(field_joins, file, o, n)
    b = t.b
    d = b.d
    actual, a, j = t.claim[0]
    assert n == actual and len(t.claim[1]) == 2
    path = b.events[n]["place"]
    c = call(b, j)
    branch = only(b.pred[b.events[n]["at"][0], 0])[0]
    test = b.blocks[branch]
    here = b.events[n]["at"][0]
    other = only(x[0] for x in test["targets"] if x[0] != here)
    origin = only(b.defs[test["tested"]["local"]])
    for index, (target, *bounds) in enumerate(t.claim[1]):
        t.detach(index)
        m = d.marks[target]
        for attr, value in [("endpoints", ("other", None)), ("role", "title"), ("end", 9999),
                            ("symbols", ("other", ""))]:
            t.reject([(d.marks, target, replace(m, **{attr: value}))], attr)
        for style, (start, count) in enumerate(bounds):
            for cue, words in b.by_target[target].words[style][start:start+count]:
                text = list(m.words)
                text[style] = text[style].replace(cue + words, "Different transfer.")
                t.reject([(d.marks, target, replace(m, words=text))], "sentence " + str(style))
    m = b.by_target[t.claim[1][0][0]].m
    dest = m.endpoints[0]
    receiver = only(u for u in d.hir["use"] if u[4] == o and u[0] == b.site(n)["span"][0])
    tag = only(h for h in b.d.tokens if receiver[:2] in b.d.tokens[h])
    last = only(h for h in b.d.tokens[dest] if h[1] == b.site(n)["span"][1])
    t.reject([(d.tokens, dest, d.tokens[dest] - {last})], "field token")
    t.reject([(d.tokens, tag, d.tokens[tag] - {receiver[:2]})], "parent token")
    glyph = only(v for v in b.lines[m.line] if v.m.role == "fn" and v.m.endpoints == m.endpoints)
    g = d.marks[glyph.target]
    t.reject([(d.marks, glyph.target, replace(g, hit=None))], "unreachable drop")
    t.reject([(d.tokens, g.handle, d.tokens[g.handle] - {c.written[6:8]})], "drop token")
    t.reject([(d.hir, "field", [])], "field access")
    t.reject([(d.hir, "leg", [])], "source arm")
    t.reject([(d.hir, "argument", [])], "written position")
    t.reject([(d.hir["use"], d.hir["use"].index(receiver), (*receiver[:5], 2, 3, *receiver[7:]))], "binding")
    t.reject([(test, "switch", [["1", test["switch"][0][1]]])], "opposite edge")
    t.reject([(test, "tested", path)], "different test")
    t.reject([(b.blocks[other], "real", False)], "unavailable other arm")
    out = route(b, other)[1][0]
    t.reject([(b.blocks[out], "targets", [[here, 0]])], "no shared join")
    t.change(using(b, origin), "copy_type", False)
    t.change(sole(b, origin), "op", "Call")
    t.change(n, "place", dict(path, projection=[{"field": 99}]))
    t.change(n, "fields", ["other"])
    t.change(n, "copy_type", True)
    t.change(n, "move_out", [])
    t.change(a, "unsize_slice", True)
    t.change(j, "type", "Other")
    t.change(j, "move_out", [])
    t.change(j, "ordinal", 0)
    t.change(c.result, "callee", "other")
    t.wording("At the join", "After the call", 1)
    t.wording("to drop", "to take", 0)
    return t


a = "known_bugs/1666_struct_last_move_in_arms"
check(a, 9, 8)
check(a, 9, 17).wording("o.p.a", "o.p.b", 0)
check(a, 10, 7)
check("known_bugs/1595_struct_arm_parts_moved", 53, 7)
for f in ["known_bugs/1728_struct_nested_maybe_moves", "rv3_issues/1728_struct_inner_fields_moved_one_per_path"]:
    check(f, 9, 6).wording("p.i.a", "p.i.b", 1)
    check(f, 9, 11).wording("else branch", "then branch", 0)
for n in [8, 17]:
    check("rv3_issues/1666_struct_last_field_moved_in_every_arm", 9, n)
summary()
