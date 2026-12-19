"""A delivery cannot replace the statement about the write."""
from observe_case import Trial, only, replace, summary
from rv3_link_reference_stores import reference_stores, store


def check(f, o, n):
    t = Trial(reference_stores, f, o, n)
    b, d = t.b, t.d
    ids, refs, _ = t.claim
    assert ids == (n,) and len(refs) == 4
    l, i, op, end, name, dest, src, receipts, via = store(b, n)
    a, read, stage, *chain, sent, _, _ = via
    target, edge = (d.marks[refs[h][0]] for h in (0, 3))
    for h, (pos, *cuts) in enumerate(refs):
        m = d.marks[pos]
        if h in (0, 3):
            t.detach(h)
            for attr, val in [("end", 999), ("role", "title"), ("symbols", ("other", "wrong"))]:
                t.reject([(d.marks, pos, replace(m, **{attr: val}))], attr)
        for style, (k, width) in enumerate(cuts):
            for cue, caption in b.by_target[pos].words[style][k:k+width]:
                for old in (cue, caption):
                    if old:
                        words = list(m.words)
                        words[style] = words[style].replace(old, "Something else.")
                        t.reject([(d.marks, pos, replace(m, words=words))], "words " + str(style))
    for handle, span in [(target.handle, (op[6]+dest.count("*"), op[7])), (edge.endpoints[0], (op[10]+1, op[11]))]:
        key = d.chosen[handle]
        for token in (span, (key.start, key.stop)):
            t.reject([(d.tokens, handle, d.tokens[handle]-{token})], "token")
        t.reject([(d.chosen, handle, replace(key, body=-1))], "owner")
    for k in ("use", "address", "operation"):
        t.reject([(d.hir, k, [])], k)
    loan = b.events[read]["loan"]
    t.reject([(b.raw["loans"][loan], "kind", "Mut { kind: Default }")], "loan")
    t.change(read, "store", b.events[i]["place"])
    t.change(read, "kind", "Mut { kind: Default }")
    t.change(read, "place", dict(local=l, projection=[]))
    t.change(stage, "type", "Other")
    if chain:
        indirect, put = chain
        t.change(indirect, "kind", "Mut { kind: Default }")
        t.change(indirect, "place", dict(local=l, projection=["deref"]))
        t.change(put, "op", "Use")
    t.change(a, "type", "Other")
    t.change(a, "place", b.events[n]["place"])
    t.change(sent, "move_out", [])
    t.change(sent, "copy_type", False)
    t.change(sent, "ordinal", 1)
    t.change(i, "type", "&mut u8")
    t.change(i, "op", "Ref")
    t.change(i, "fields", ["wrong"])
    # ReferentWrite is derived from this exact assignment.
    depth = dest.count("*")
    t.change(i, "place", dict(local=l, projection=["deref"] * (3-depth)))
    t.change(i, "successor", [0, 0])
    t.change(end, "also_defines", True)
    t.change(end, "place", b.events[read]["place"])
    t.reject([(b.v[l], "immutable_ref", True)], "receiver")
    t.reject([(b.v[l], "ty", "&mut &u64")], "pointer type")


for o, i in [(3, 51), (5, 135), (6, 159), (6, 509)]:
    check("iter_mut_holder_1399", o, i)
check("iter_next_into_holder_1395", 4, 105)
check("pointer_into_holder_1382", 6, 43)
check("alias_d_nested", 8, 31)
check("alias_d_via", 8, 25)
check("fubatch1_rt38_shared_of_mut_vs_mut_of_shared", 3, 80)
check("mut_ref_to_ref_write_end_904", 8, 31)
summary()
