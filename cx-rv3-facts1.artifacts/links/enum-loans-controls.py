"""Keep the exact variant, reborrow, arm and each delivery on that arm."""
from observe_case import Trial, only, replace, summary
from rv3_link_enum_loans import carried, cut, enum_loans, variant


def check(f, o, i):
    t = Trial(enum_loans, f, o, i)
    b, d = t.b, t.d
    ids, refs, _ = t.claim
    k, n, tag = variant(b, i)
    x = carried(b, i, n)
    nested = bool(b.events[x]["aggregate"])
    if nested:
        assert not k and b.events[x]["aggregate"]["constants"] == [1]
        t.change(x, "aggregate", dict(kind="tuple", arity=2, constants=[0]))
        t.reject([(d.hir, "literal", [])], "constant")
        t.reject([(d.hir, "member_expr", [])], "member")
        t.change(n, "ordinal", 1)
        t.change(n, "move_out", [])
        n = only(b.peers(b.events[x]["at"], "Move"))
    m = b.definition(n)
    j = only(b.peers(b.events[m]["at"], "Borrow"))
    assert len(refs) == (3 if nested or k else 2)
    assert len(ids) == (5 if nested else 2 if k else 3)
    assert j not in ids and (m in ids) == (not k)
    for h, (pos, *cuts) in enumerate(refs):
        t.detach(h)
        mark = d.marks[pos]
        for prop, val in [("end", 999), ("role", "title"), ("symbols", ("bad", "wrong"))]:
            t.reject([(d.marks, pos, replace(mark, **{prop: val}))], prop)
        for style, (a, width) in enumerate(cuts):
            for cue, caption in b.by_target[pos].words[style][a:a+width]:
                for old in (cue, caption):
                    if old:
                        words = list(mark.words)
                        words[style] = words[style].replace(old, "Another effect.")
                        t.reject([(d.marks, pos, replace(mark, words=words))], "words " + str(style))
    src = d.marks[refs[0 if k else 1][0]]
    for token in [(src.binding.start, src.binding.stop), tuple(b.site(j)["span"])]:
        t.reject([(d.tokens, src.handle, d.tokens[src.handle] - {token})], "parameter token")
    for name in ("use", "definition", "body", "case", "payload", "leg"):
        t.reject([(d.hir, name, [])], name)
    if k:
        t.reject([(d.hir, "initializer", [])], "initializer")
        dst = d.marks[refs[1][0]]
        token = dst.binding.start, dst.binding.stop
        t.reject([(d.tokens, dst.handle, d.tokens[dst.handle] - {token})], "destination token")
    a = b.events[i]["aggregate"]
    for change in (dict(variant=8), dict(fields=["x"]), dict(name="Other"), dict(constants=[0])):
        t.change(i, "aggregate", dict(a, **change))
    t.change(n, "ordinal", 2)
    t.change(n, "move_out", [])
    t.change(n, "copy_type", False)
    t.change(n, "type", "&Other")
    t.change(m, "op", "Use")
    t.change(m, "auto_ref", False)
    t.change(j, "place", dict(local=src.binding.local, projection=[]))
    t.change(j, "kind", "Mut")
    block, point = b.events[j]["at"]
    t.reject([(t.raw["inferred"], str(b.events[j]["region"]), f"bb{block}[{point}]")], "liveness")
    _, via = cut(b, i)
    split = b.blocks[b.events[via[-1]]["at"][0]]
    t.reject([(split, "switch", [])], "switch")
    t.change(via[-1], "ordinal", 3)


check("rv3_call_holder_review", 19, 18)
check("rv3_call_holder_review", 29, 20)
check("rv3_call_holders", 11, 20)
check("typed_loan_holders", 17, 19)
check("typed_loan_holders", 17, 33)
summary()
