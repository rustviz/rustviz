"""Require a typed field path, a selected exit and disjoint earlier moves."""
from observe_case import Trial, only, replace, summary
from rv3_link_field_exits import field_exits, origin, returned


def check(f, o, i):
    t = Trial(field_exits, f, o, i)
    b, d = t.b, t.d
    ids, refs, _ = t.claim
    n, explicit, split = returned(b, i)
    assert ids == (i, n) and len(refs) == 2
    for h, (pos, *cuts) in enumerate(refs):
        t.detach(h)
        m = d.marks[pos]
        for attr, val in [("end", 999), ("role", "title"), ("symbols", ("other", "wrong"))]:
            t.reject([(d.marks, pos, replace(m, **{attr: val}))], attr)
        for style, (k, width) in enumerate(cuts):
            for cue, caption in b.by_target[pos].words[style][k:k+width]:
                for old in (cue, caption):
                    if old:
                        words = list(m.words)
                        words[style] = words[style].replace(old, "Something else.")
                        t.reject([(d.marks, pos, replace(m, words=words))], "words " + str(style))
    key = m.binding
    token = (key.start, key.stop)
    root = only(k for k, col in d.columns.items() if col == key.name and token in d.tokens[k])
    x, y = b.site(n)["span"]
    path = b.events[n]["place"]["projection"]
    col = key.name
    z = x + len(col.encode())
    for handle, span in [(root, token), (root, (x, z))]:
        t.reject([(d.tokens, handle, d.tokens[handle]-{span})], "root token")
    for pos, name in enumerate(b.events[n]["fields"]):
        col += "." + name
        pos1 = x + len(col.encode())
        handle = only(k for k, c in d.columns.items() if c == col and (z+1, pos1) in d.tokens[k])
        t.reject([(d.tokens, handle, d.tokens[handle]-{(z+1, pos1)})], "field token")
        t.change(n, "place", dict(local=key.local, projection=path[:pos]+[{"field": 9}]+path[pos+1:]))
        z = pos1
    assert z == y
    t.reject([(d.members, key, {(0,): "wrong"})], "member name")
    for name in ("field", "use", "failure" if split[0] == "variant" else "leg"):
        t.reject([(d.hir, name, [])], name)
    if explicit:
        t.reject([(d.hir, "return", [])], "return")
    t.reject([(b.blocks[split[2]], "switch", [])], "switch")
    if split[0] == "variant":
        t.change(split[4], "input", b.events[n]["place"])
        t.reject([(d.hir, "initializer", [])], "initializer")
    start, *prior = origin(b, n, key)
    if b.events[start]["k"] == "Assignment":
        t.change(start, "type", "Other")
        t.change(start, "aggregate", None)
    for j in prior:
        t.change(j, "place", b.events[n]["place"])
        t.change(j, "fields", ["other"])
    t.change(i, "place", b.events[n]["place"])
    t.change(i, "type", "X")
    t.change(n, "ordinal", 1)
    t.change(n, "fields", ["other"])
    t.change(n, "move_out", [])
    t.change(n, "copy_type", True)
    t.change(n, "type", "Other")


for o, i in [(12, 11), (13, 13), (14, 11), (15, 17)]:
    check("early_return_field_1141", o, i)
for i in (17, 19):
    check("known_bugs/1666_struct_last_move_in_arms", 10, i)
check("combos/return_moves_one_field_while_dropping_disjoint_sibling", 6, 5)
check("combos/let_else_partial_move_of_struct_field", 6, 3)
summary()
