"""Corrupt the receiver, the real format argument or its normal return."""
from observe_case import Trial, replace, summary
from rv3_link_formatted_derefs import chain, formatted_derefs


def check(f, owner, n):
    t = Trial(formatted_derefs, f, owner, n)
    b, d = t.b, t.d
    q, label, via = chain(b, n)
    assert t.claim[0] == (q.store, q.moved, n)
    pos, *_ = t.claim[1][0]
    t.detach(0)
    m = d.marks[pos]
    t.reject([(d.marks, pos, replace(m, role="call"))], "role")
    t.reject([(d.marks, pos, replace(m, end=m.line+1))], "extent")
    t.reject([(d.marks, pos, replace(m, endpoints=("other", None)))], "endpoint")
    t.wording(label, "other!")
    t.wording("*"+m.column, m.column)
    t.wording("ends", "continues")
    for style in range(2):
        for cue, word in b.by_target[pos].words[style]:
            words = list(m.words)
            words[style] = words[style].replace(cue+word, "In the else branch, "+word)
            t.reject([(d.marks, pos, replace(m, words=words))], "path "+str(style))
    key = m.binding
    start, stop = b.site(q.first)["span"]
    root = next(h for h, k in d.chosen.items() if k == key and d.columns[h] == key.name)
    use = next(h for h in d.hir["use"] if h[4] == owner and h[0] == start)
    for span in (use[:2], (key.start, key.stop)):
        t.reject([(d.tokens, root, d.tokens[root]-{span})], "token")
    t.reject([(d.by_definition, (owner, key.start, key.stop), None)], "binding")
    t.reject([(d.hir, "use", d.hir["use"]*2)], "ambiguous root")
    if m.handle != root:
        span = (use[1]+1, stop)
        t.reject([(d.tokens, m.handle, d.tokens[m.handle]-{span})], "field token")
        t.reject([(d.hir, "field", [])], "field expression")
        t.change(q.first, "fields", ["other"])
        t.change(q.first, "place", dict(local=key.local, projection=[dict(field=1)]))
    t.change(q.store, "auto_ref", False)
    t.change(q.first, "kind", "Other")
    t.change(q.moved, "ordinal", 3)
    t.change(q.moved, "copy_type", False)
    t.change(q.moved, "move_out", [])
    t.change(n, "type", "Other")
    t.change(n, "callee", "other::deref")
    j, w, first = via[:3]
    t.change(j, "place", dict(b.events[j]["place"], projection=[]))
    t.change(w, "auto_ref", False)
    t.change(first, "ordinal", 9)
    t.change(first, "move_out", [])
    t.reject([(b.site(j), "lowering", [])], "format expansion")
    t.reject([(b.blocks[b.events[via[7]]["at"][0]], "callee", "other::formatter")], "format trait")
    t.change(via[-3], "ordinal", 2)
    t.change(via[-2], "callee", "other::_print")
    t.change(via[-1], "successor", [0, 0])


check("manually_drop_by_hand", 7, 8)
check("manually_drop_local", 7, 3)
check("manually_drop_local", 8, 10)
check("manually_drop_local", 8, 82)
check("manually_drop_maybe_moved_1147", 16, 11)
check("manually_drop_maybe_moved_1147", 17, 32)
summary()
