"""Every alternative of a conditional tuple member is necessary."""
from observe_case import Trial, only, replace, summary
from rv3_link_tuple_arguments import argument, branch, member, tuple_arguments


def check(o, n, q):
    t = Trial(tuple_arguments, "conditional_literal_ctor_part_1267", o, n)
    b, d = t.b, t.d
    ids, refs, _ = t.claim
    i, _, c, _ = argument(b, q)
    assert len(ids) == 5 and n == ids[-1] and len(refs) == 4
    for h, (pos, *claimed) in enumerate(refs):
        t.detach(h)
        m = d.marks[pos]
        for prop, value in [("end", 999), ("role", "title"), ("symbols", ("bad", "wrong"))]:
            t.reject([(d.marks, pos, replace(m, **{prop: value}))], prop)
        for style, (start, size) in enumerate(claimed):
            for cue, sentence in b.by_target[pos].words[style][start:start+size]:
                for old in [cue, sentence]:
                    if old:
                        words = list(m.words)
                        words[style] = words[style].replace(old, "On this path, " if old == cue else "Changed.")
                        t.reject([(d.marks, pos, replace(m, words=words))], "words " + str(style))
        if h % 2:
            t.reject([(d.tokens, m.handle, d.tokens[m.handle] - {c.written[6:8]})], "call token")
        else:
            j = ids[h]
            src = tuple(b.site(j)["span"])
            t.reject([(d.tokens, m.handle, d.tokens[m.handle] - {src})], "source token")
            key = m.binding
            t.reject([(d.tokens, m.handle, d.tokens[m.handle] - {(key.start, key.stop)})], "source definition")
            t.change(j, "move_out", [])
            t.change(j, "place", b.events[ids[2-h]]["place"])
            t.change(j, "copy_type", True)
            t.change(ids[h+1], "op", "Cast")
            t.change(ids[h+1], "type", "T")
            t.change(only(b.defs[key.local]), "type", "T")
    for prop in ("argument", "use", "product_expr", "member_expr", "leg"):
        t.reject([(d.hir, prop, [])], prop)
    t.change(n, "move_out", [])
    t.change(n, "ordinal", 1)
    t.change(n, "type", "T")
    t.change(i, "aggregate", dict(arity=2, constants=[0], kind="tuple"))
    t.change(q, "ordinal", 3)
    t.change(q, "move_out", [])
    t.change(q, "type", "T")
    t.change(c.result, "callee", "other")
    _, test, _, prior = branch(b, member(b, i, n), ids[1])
    t.change(test, "op", "Use")
    t.change(test, "type", "u8")
    block = b.blocks[b.events[test]["at"][0]]
    t.reject([(block, "switch", [])], "branch selection")
    if prior:
        t.change(prior[0], "op", "Ref")
    else:
        t.reject([(d.hir, "match", [])], "match")


check(10, 11, 14)
check(11, 13, 18)
summary()
