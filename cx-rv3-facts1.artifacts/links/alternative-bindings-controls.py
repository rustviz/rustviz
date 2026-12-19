"""A shared name and the same field do not select a written alternative."""
from observe_case import Trial, replace, summary
from rv3_link_alternative_bindings import alternative_bindings, choice, payload, scrutinee, tuple_path


def check(f, owner, i):
    t = Trial(alternative_bindings, f, owner, i)
    b, d = t.b, t.d
    c = choice(b, i)
    n = c.read
    e = b.events[n]
    l = e["place"]["local"]
    h, key, arm = scrutinee(b, c, l)
    for j, (pos, *refs) in enumerate(t.claim[1]):
        t.detach(j)
        m = d.marks[pos]
        t.reject([(d.marks, pos, replace(m, role="title"))], "role")
        t.reject([(d.marks, pos, replace(m, end=99999))], "extent")
        t.reject([(d.marks, pos, replace(m, endpoints=("missing", None)))], "endpoint")
        t.reject([(d.marks, pos, replace(m, symbols=("other", "")))], "label")
        if m.lane:
            t.reject([(d.marks, pos, replace(m, lane=""))], "stripped lane")
        for style, (k, width) in enumerate(refs):
            head, word = b.by_target[pos].words[style][k]
            assert width == 1 and head == c.prefix
            for label, text in [("effect", head+"Changed."), ("path", word),
                                ("wrong alternative", "With the fourth pattern, "+word),
                                ("repeated", (head+word+" ")*2)]:
                words = list(m.words)
                words[style] = words[style].replace(head+word, text)
                t.reject([(d.marks, pos, replace(m, words=words))], label+" "+str(style))
    for p in ("or_part", "binding", "definition", "use", "leg" if arm else "test"):
        t.reject([(d.hir, p, [])], "absent "+p)
        t.reject([(d.hir, p, d.hir[p]*2)], "duplicate "+p)
    t.reject([(d.tokens, h, set())], "scrutinee token")
    dst = d.marks[t.claim[1][0][0]].handle
    for w in b.defs[c.local]:
        span = tuple(b.site(w)["span"])
        t.reject([(d.tokens, dst, d.tokens[dst]-{span})], "binding token")
    t.change(i, "type", "Other")
    t.change(i, "op", "Ref")
    t.change(n, "type", "Other")
    t.change(n, "copy_type", not e["copy_type"])
    t.change(n, "move_out", [] if e["move_out"] else [1])
    t.change(n, "ordinal", 2)
    t.change(n, "place", dict(local=l, projection=[]))
    t.change(n, "fields", ["7"])
    if tuple_path(e):
        t.reject([(d.hir, "member", [])], "missing tuple field")
    else:
        case = payload(b, n)[0]
        t.change(case[-1], "input", dict(local=c.local, projection=[]))
        t.change(case[-1], "variants", [])


check("or_pattern_arms", 3, 219)
check("rv3_closure_review", 7, 54)
check("or_pattern_join_review", 3, 2)
check("or_pattern_join_review", 3, 8)
check("or_pattern_join_review", 4, 26)
check("or_pattern_let_different_places_copy", 3, 7)
check("or_pattern_struct_different_places", 8, 140)
check("rv3_issues/1804_or_pattern_sibling_bindings", 3, 6)
summary()
