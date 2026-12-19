"""Check both sides of a swap, including all four uses of the two names."""
from observe_case import Trial, replace, summary
from rv3_observe import only
from rv3_link_reference_swaps import exchange, packet, reference_swaps


def check(f, o, n):
    t = Trial(reference_swaps, f, o, n)
    b, d = t.b, t.d
    ids, refs, _ = t.claim
    assert len(ids) == 12 and len(refs) == 2
    q = packet(b, n+6)
    x, y = exchange(b, q)
    assert ids == (*x.steps, *y.steps) and not b.reasons[q.event]
    for pos, part in enumerate((x, y)):
        p, *cuts = refs[pos]
        m = d.marks[p]
        t.detach(pos)
        for attr, val in [("end", 999), ("role", "title"), ("symbols", ("other", "")),
                          ("endpoints", ("wrong", None))]:
            t.reject([(d.marks, p, replace(m, **{attr: val}))], attr)
        for style, (first, count) in enumerate(cuts):
            words = b.by_target[p].words[style]
            assert first == 0 and count == len(words)
            for _, text in words:
                changed = list(m.words)
                changed[style] = changed[style].replace(text, "Something else.")
                t.reject([(d.marks, p, replace(m, words=changed))], "words " + str(style))
            changed = list(m.words)
            changed[style] = " ".join(v for _, v in [words[-2], *words[:-2], words[-1]])
            t.reject([(d.marks, p, replace(m, words=changed))], "receipt before loss")
        i, a, j, k, h, r = part.steps
        last, u, move, z = part.via
        key = b.by_target[p].m.binding
        opposite = (x, y)[1-pos]
        for token in [(key.start, key.stop), tuple(b.site(i)["span"]), tuple(b.site(opposite.via[-1])["span"])]:
            t.reject([(d.tokens, m.handle, d.tokens[m.handle]-{token})], "token")
        for row in (i, j, k, move):
            t.change(row, "move_out", [])
            t.change(row, "copy_type", True)
            t.change(row, "ordinal", 9)
            t.change(row, "type", "Other")
        for row in (a, h, r, z):
            t.change(row, "op", "Cast")
            t.change(row, "successor", [0, 0])
            t.change(row, "type", "Other")
        t.change(last, "also_defines", True)
        t.change(u, "kind", "Shared")
        t.change(u, "loan", b.events[opposite.via[1]]["loan"])
        t.change(u, "place", dict(local=b.events[u]["place"]["local"], projection=[]))
        t.change(r, "auto_ref", False)
        t.change(k, "fields", [str(1-pos)])
        t.change(k, "place", b.events[opposite.steps[3]]["place"])
        t.change(z, "place", b.events[opposite.via[-1]]["place"])
        t.change(i, "place", b.events[opposite.steps[0]]["place"])
        t.reject([(b.v[b.events[h]["place"]["local"]], "user", False)], "hidden binding")
        t.reject([(b.v[part.source], "immutable_ref", True)], "mutability")
    for name in ("product_expr", "member_expr", "use", "operation", "initializer", "definition", "editable"):
        t.reject([(d.hir, name, [])], name)
    t.change(q.event, "aggregate", dict(q.shape, arity=3))
    t.change(q.event, "aggregate", dict(q.shape, constants=[1]))
    t.change(q.event, "aggregate", dict(q.shape, kind="array"))
    t.change(q.event, "type", "Other")
    t.change(q.event, "unsize_slice", True)
    t.reject([(b.blocks[b.events[q.event]["at"][0]], "cleanup", True)], "cleanup")
    for i, j in [(x.steps[2], y.steps[2]), (x.steps[0], y.steps[0]), (x.steps[3], y.steps[3])]:
        raw_i, raw_j = (only(e for e in t.raw["events"] if e == b.events[p]) for p in (i, j))
        assert raw_i and raw_j
        t.reject([(raw_i, "place", b.events[j]["place"]),
                  (raw_j, "place", b.events[i]["place"])], "transposed inputs")


check("borrow_end_nll", 10, 10)
check("destructure_cycle_1343", 5, 140)
check("ref_swap_keeps_borrow", 3, 221)
summary()
