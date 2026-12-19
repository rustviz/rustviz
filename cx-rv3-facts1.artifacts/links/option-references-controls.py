"""The chosen variant, the receiving binding and its two clauses in order."""
from observe_case import Trial, only, replace, summary
from rv3_link_option_references import matched, option_references


def check(f, o, i, which=0):
    x = Trial(option_references, f, o, i + which)
    b = x.b
    d = b.d
    n = i + 1
    assert x.claim[0] == (i, n) and len(x.claim[1]) == 2
    src, dst, use, leg = matched(b, i, n)
    lost, hit = [b.by_target[v[0]] for v in x.claim[1]]
    arrow = only(t for t in b.lines[hit.m.line] if t.m.role == "arrow"
                 and t.m.endpoints == (lost.m.handle, hit.m.handle))
    assert arrow
    for ix, t in enumerate((lost, hit, arrow)):
        pos = t.target
        m = d.marks[pos]
        if ix < 2:
            x.detach(ix)
            key = t.m.binding
            x.reject([(d.by_definition, (o, key.start, key.stop), None)], "definition")
        else:
            for attr, val in [("line", 9999), ("lane", "9999.1"), ("hit", None)]:
                x.reject([(d.marks, pos, replace(m, **{attr: val}))], attr)
        for attr, val in [("role", "title"), ("end", 9999), ("endpoints", (None, "other")),
                          ("symbols", ("wrong", ""))]:
            x.reject([(d.marks, pos, replace(m, **{attr: val}))], attr)
        for s, seq in enumerate(t.words):
            for cue, text in seq[:1 if ix == 2 else 2]:
                words = list(m.words)
                words[s] = words[s].replace(cue + text, "Another event.")
                x.reject([(d.marks, pos, replace(m, words=words))], "sentence " + str(s))
            words = list(m.words)
            words[s] = words[s].replace("In the Some arm", "In the None arm")
            x.reject([(d.marks, pos, replace(m, words=words))], "path " + str(s))
            if ix == 1:
                words = list(m.words)
                words[s] = "In the Some arm, push borrows *e mutably. " + words[s]
                x.reject([(d.marks, pos, replace(m, words=words))], "receipt order " + str(s))
    x.reject([(d.tokens, lost.m.handle, d.tokens[lost.m.handle] - {use[:2]})], "input token")
    h = hit.m.handle
    key = hit.m.binding
    token = (key.start, key.stop)
    if token not in d.tokens[h]:
        v = only(u for u in d.hir["use"] if u[4:7] == (o, *token))
        token = v[:2]
        for role, row in (("bracket", key.line), ("call", v[2]), ("dot", v[2])):
            pos = only(t.target for t in b.lines[row] if t.m.role == role and t.m.handle == h)
            m = d.marks[pos]
            x.reject([(d.marks, pos, replace(m, end=9999))], role + " segment")
            x.reject([(d.marks, pos, replace(m, symbols=("other", "")))], role + " owner")
        for k in ("argument", "application"):
            x.reject([(d.hir, k, [])], k)
        x.reject([(d.hir, "use", d.hir["use"] + [v])], "second receiver")
    x.reject([(d.tokens, h, d.tokens[h] - {token})], "binding token")
    for k in ("definition", "binding", "test", "use"):
        x.reject([(d.hir, k, [])], k)
    x.reject([(d.hir, "test", d.hir["test"] * 2)], "second test")
    x.reject([(b.v[src], "ty", "std::option::Option<i32>")], "input type")
    x.reject([(b.v[dst], "immutable_ref", True)], "shared")
    x.change(n, "move_out", [])
    x.change(n, "copy_type", True)
    x.change(n, "ordinal", 1)
    x.change(n, "type", "Other")
    x.change(n, "op", "Call")
    x.change(n, "place", dict(local=src, projection=[dict(downcast=0), dict(field=0)]))
    x.change(n, "place", dict(local=src, projection=[dict(downcast=1), dict(field=1)]))
    x.change(i, "type", "Other")
    x.change(i, "op", "Ref")
    x.change(i, "successor", [0, 0])
    x.change(i, "unsize_slice", True)
    branch, disc = b.placements[b.reasons[i][0]]["via"]
    x.change(disc, "op", "Use")
    x.change(disc, "input", dict(local=dst, projection=[]))
    x.change(branch, "op", "Call")


check("cond_holder_moved_1464", 3, 35)
check("cond_holder_moved_1464", 3, 130, 1)
check("cond_holder_local_ref_1475", 3, 38, 1)
check("cond_holder_local_ref_1475", 3, 143)
check("same_name_bindings_1400", 3, 30)
check("same_name_bindings_1400", 3, 60, 1)
check("same_name_bindings_1400", 5, 76)
check("shapes/v13b_f03_option_mut_juggle", 3, 57, 1)
summary()
