"""Require every adjusted reference, field and position on the way out."""
from observe_case import Trial, replace, summary
from rv3_calls import call
from rv3_link_indexed_returns import chain, indexed_returns, subscript


def check(f, o, n):
    t = Trial(indexed_returns, f, o, n)
    b, d = t.b, t.d
    q = subscript(b, n)
    steps = chain(b, q)
    assert t.claim[0][-2:] == (n, steps[-1])
    assert q.mutable == (len(t.claim[0]) == 2)
    for j, (pos, *_) in enumerate(t.claim[1]):
        t.detach(j)
        m = d.marks[pos]
        t.reject([(d.marks, pos, replace(m, role="title"))], "role")
        t.reject([(d.marks, pos, replace(m, end=9999))], "extent")
        t.reject([(d.marks, pos, replace(m, symbols=("other", "")))], "symbol")
        for style, text in enumerate(m.words):
            for cue, word in b.by_target[pos].words[style]:
                for label, new in [("words", "Unrelated."), ("path", "In the Some arm, "+word)]:
                    words = list(m.words)
                    words[style] = text.replace(cue+word, new)
                    t.reject([(d.marks, pos, replace(m, words=words))], label+" "+str(style))
    dot = d.marks[t.claim[1][0][0]]
    key = dot.binding
    h = next(h for h, k in d.chosen.items() if k == key and d.columns[h] == key.name)
    use = next(u for u in d.hir["use"] if u[4] == o and u[0] == q.op[0])
    for span in (use[:2], (key.start, key.stop)):
        t.reject([(d.tokens, h, d.tokens[h]-{span})], "missing token")
    t.reject([(d.by_definition, (o, key.start, key.stop), None)], "definition")
    for k in ("operation", "address", "use"):
        t.reject([(d.hir, k, [])], "missing "+k)
        t.reject([(d.hir, k, d.hir[k]*2)], "duplicate "+k)
    t.reject([(d.hir, name, []) for name in ("tail", "stmt") if d.hir[name]], "return context")
    c = call(b, n)
    if 2 in c.args:
        w = b.definition(c.args[2])
        t.change(c.args[2], "move_out", [])
        t.change(w, "type", "Other")
    else:
        t.reject([(d.hir, "literal", [])], "missing position")
    t.reject([(b.v[key.local], "arg", False)], "parameter")
    t.change(q.loan, "kind", "Other")
    t.change(q.stage, "auto_ref", False)
    t.change(q.moved, "ordinal", 9)
    t.change(q.moved, "move_out", [])
    t.change(n, "callee", "other::index")
    t.change(n, "type", "Other")
    if not q.mutable:
        t.reject([(d.hir, "field", [])], "missing field")
        t.change(q.loan, "fields", ["other"])
        t.change(q.loan, "place", dict(local=key.local, projection=["deref"]))
    for i, w in zip(steps[::2], steps[1::2]):
        r = b.events[i]
        t.change(i, "place", dict(r["place"], projection=[]))
        t.change(i, "kind", "Other")
        t.change(w, "type", "Other")
        t.change(w, "auto_ref", False)
        t.change(w, "unsize_slice", True)
        regions = b.raw["indexed" if q.mutable else "inferred"]
        t.reject([(regions, str(r["region"]), "{}")], "missing region")
    t.reject([(b.v[0], "ty", "Other")], "return type")
    t.change(steps[-1], "op", "Use")


check("return_elem_reborrow", 3, 5)
check("return_elem_reborrow", 7, 21)
check("fn_ret_ref_mut", 3, 5)
check("return_reborrow_tail_784", 8, 5)
check("nfix1_returned_signature_region", 12, 6)
summary()
