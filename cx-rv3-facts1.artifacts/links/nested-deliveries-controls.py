"""Require the full field path, source, pattern dot and owned temporary."""
from observe_case import Trial, only, replace, summary
from rv3_link_nested_deliveries import nested_deliveries, route


def check(f, o, i, w):
    t = Trial(nested_deliveries, f, o, i)
    b, d = t.b, t.d
    top, inner, path, steps, into, n = route(b, w)
    ids, refs, _ = t.claim
    assert ids == steps and len(refs) == (4 if path[0] == "0" else 5)
    seen = set()
    for r, (pos, *spans) in enumerate(refs):
        m = d.marks[pos]
        if pos not in seen:
            seen.add(pos)
            t.detach(r)
            t.reject([(d.marks, pos, replace(m, role="title"))], "role")
            t.reject([(d.marks, pos, replace(m, end=999))], "extent")
        for style, (start, width) in enumerate(spans):
            for head, word in b.by_target[pos].words[style][start:start+width]:
                for label, new in [("clause", "Unrelated."), ("branch", "In the else branch, "+word)]:
                    words = list(m.words)
                    words[style] = words[style].replace(head+word, new)
                    t.reject([(d.marks, pos, replace(m, words=words))], label+" "+str(style))
    source = d.marks[refs[0][0]]
    dest = d.marks[refs[2][0]]
    for m in (source, dest):
        key = m.binding
        span = (key.start, key.stop)
        t.reject([(d.tokens, m.handle, d.tokens[m.handle]-{span})], "declaration")
        t.reject([(d.by_definition, (o, *span), None)], "binding")
    span = tuple(b.site(steps[0])["span"])
    t.reject([(d.tokens, source.handle, d.tokens[source.handle]-{span})], "source token")
    for h in ("use", "definition"):
        t.reject([(d.hir, h, [])], "absent "+h)
        t.reject([(d.hir, h, d.hir[h]*2)], "duplicate "+h)
    for k in (steps[0], steps[2], into, n):
        t.change(k, "move_out", [])
        t.change(k, "copy_type", True)
        t.change(k, "type", "Other")
    for k in (steps[2], into):
        t.change(k, "ordinal", 91)
    t.change(n, "fields", ["0", "1"])
    t.change(n, "place", dict(local=top.local, projection=[dict(field=int(path[0])), dict(field=1)]))
    t.change(w, "type", "Other")
    for q in (inner, top):
        a = only(e for e in b.raw["events"] if e == b.events[q.event])["aggregate"]
        t.reject([(a, "arity", a["arity"]+1)], "aggregate arity")
        t.change(q.event, "type", "Other")
    if inner.shape["kind"] == "struct":
        t.reject([(d.hir, "argument", [])], "constructor input")
    return t


check("ctor_let_950", 14, 2, 9)
check("or_pattern_tuple_scrutinee_nested", 4, 6, 25)
check("tuple_scrutinee_nested", 3, 6, 21)
check("value_not_resource_1163", 17, 4, 17)
summary()
