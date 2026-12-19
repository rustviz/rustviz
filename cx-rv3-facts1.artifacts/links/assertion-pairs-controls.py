"""The source declaration, both fields and the real macro comparison."""
from observe_case import Trial, only, replace, summary
from rv3_link_assertion_pairs import assertion_pairs, comparison
from rv3_receipts import inputs


def check(f, owner, i, which):
    trial = Trial(assertion_pairs, f, owner, i)
    b, d = trial.b, trial.d
    ids, hits, _ = trial.claim
    borrow, pack, cmp = b.placements[only(b.reasons[i])]["via"]
    mac, sides, result = comparison(b, pack)
    assert result == cmp and sides[which] == borrow
    for h, (pos, *bounds) in enumerate(hits):
        m = d.marks[pos]
        if h % 2 == 0:
            trial.detach(h)
            for k, v in [("end", 999), ("role", "title"), ("symbols", ("other", "")),
                         ("handle", "other"), ("endpoints", ("other", None))]:
                trial.reject([(d.marks, pos, replace(m, **{k: v}))], k)
            key = b.by_target[pos].m.binding
            trial.reject([(d.equivalent, (owner, key.start, key.stop), [key, key])], "ambiguous")
            span = tuple(b.site(ids[1 if h == 0 else 4])["span"])
            trial.reject([(d.tokens, m.handle, d.tokens[m.handle] - {span})], "source token")
        for style, (start, width) in enumerate(bounds):
            assert width == 1
            old = b.by_target[pos].words[style][start][1]
            words = list(m.words)
            words[style] = words[style].replace(old, "Another value.")
            trial.reject([(d.marks, pos, replace(m, words=words))], "words " + str(style))
            words[style] = m.words[style].replace(old, "On this path, " + old)
            trial.reject([(d.marks, pos, replace(m, words=words))], "path " + str(style))
    for k in ("use", "definition", "product_expr", "member_expr"):
        trial.reject([(d.hir, k, [])], "missing " + k)
        trial.reject([(d.hir, k, d.hir[k] * 2)], "duplicate " + k)
    for q in ids:
        e = b.events[q]
        trial.change(q, "place", dict(e["place"], projection=[dict(field=2)]))
        trial.change(q, "type", "Other")
        if e["k"] in ("Move", "Copy"):
            trial.change(q, "copy_type", False)
            trial.change(q, "ordinal", 3)
            if e["k"] == "Move":
                trial.change(q, "move_out", [])
        elif q != i:
            trial.change(q, "unsize_slice", True)
    for q in [pack, i]:
        trial.change(q, "aggregate", dict(b.events[q]["aggregate"], arity=3))
        args = inputs(b, q)
        a, z = [only(r for r in b.raw["events"] if r == b.events[j]) for j in args.values()]
        trial.reject([(a, "ordinal", 1), (z, "ordinal", 0)], "exchanged fields")
    for k in [pack, cmp, *sides]:
        trial.reject([(b.site(k), "macros", [["other", mac[1]]])], "different expansion")
    for k in sides:
        trial.change(k, "kind", "Other")
        trial.change(k, "store", dict(local=0, projection=[]))
        q = b.events[k]
        regions = b.raw["indexed" if q["loan"] is not None else "inferred"]
        trial.reject([(regions, str(q["region"]), "")], "region")
    trial.change(cmp, "arity", 3)
    trial.change(cmp, "callee", "other")
    trial.reject([(b.blocks[b.events[cmp]["at"][0]], "callee", "other")], "comparison")


for j in (33, 125):
    check("identity_by_mir_local", 9, j, 0)
for j in (74, 205):
    check("rv3_mf2_staging_occurrences", 18, j, 1)
summary()
