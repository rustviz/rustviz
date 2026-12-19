"""Two subscripts on the same row require two distinct, ordered receipts."""
from observe_case import Trial, replace, summary
from rv3_link_indexed_receivers import indexed_receivers, proofs, receiver


def check(f, n):
    t = Trial(indexed_receivers, f, 3, n)
    b, d = t.b, t.d
    group = list(proofs(b))
    assert len(group) == 2 and [x[0][1] for x in group].count(n) == 1
    assert list(t.claim[0]) == next(x[0][1:3] for x in group if x[0][1] == n)
    for j, (pos, *_) in enumerate(t.claim[1]):
        t.detach(j)
        m = d.marks[pos]
        t.reject([(d.marks, pos, replace(m, role="title"))], "wrong role")
        t.reject([(d.marks, pos, replace(m, end=m.line+1))], "extent")
        t.reject([(d.marks, pos, replace(m, symbols=("other", "")))], "wrong receiver")
        t.reject([(d.marks, pos, replace(m, endpoints=("other", None)))], "wrong endpoint")
        for src, dest in [("[0]", "[1]"), ("[1]", "[0]"), ("len", "sort")]:
            t.wording(src, dest, j)
        for style in range(2):
            words = list(m.words)
            parts = [cue+word for cue, word in b.by_target[pos].words[style]]
            words[style] = " ".join(parts[2:] + parts[:2])
            t.reject([(d.marks, pos, replace(m, words=words))], "reversed order")
            for cue, word in b.by_target[pos].words[style]:
                words[style] = m.words[style].replace(cue+word, "On this path, "+word)
                t.reject([(d.marks, pos, replace(m, words=words))], "different path")
    for h in ("operation", "literal", "argument", "application", "use"):
        t.reject([(d.hir, h, [])], "missing "+h)
        t.reject([(d.hir, h, d.hir[h]*2)], "duplicate "+h)
    key = m.binding
    t.reject([(d.by_definition, (3, key.start, key.stop), None)], "wrong definition")
    t.reject([(d.chosen, m.handle, replace(key, body=99999))], "wrong handle")
    for j, (ids, _, via) in enumerate(group):
        i, a, n, end = ids
        c, shape, pos, _, bounds = receiver(b, i)
        use = shape[0][:2]
        t.reject([(d.tokens, m.handle, d.tokens[m.handle]-{use})], "absent use")
        t.change(i, "kind", "Mut { kind: Default }")
        infos, region = t.raw["inferred"], str(b.events[i]["region"])
        t.reject([(infos, region, "{}")], "empty region")
        t.change(i, "place", b.events[group[1-j][0][0]]["place"])
        t.change(i, "store", b.events[group[1-j][0][0]]["store"])
        t.change(a, "auto_ref", False)
        t.change(a, "unsize_slice", True)
        t.change(a, "type", "Other")
        t.change(n, "ordinal", 2)
        t.change(n, "move_out", [])
        t.change(n, "copy_type", False)
        t.change(n, "type", "Other")
        point = "bb%d[%d]" % tuple(b.events[end]["successor"])
        t.reject([(infos, region, infos[region]+" "+point)], "delayed end")
        t.change(c.result, "callee", "different::len")
        t.reject([(c.block, "method", False)], "free function")
        t.reject([(c.block, "arguments", c.block["arguments"]*2)], "extra input")
        literal, cmp, test, first, second, *rest = bounds
        t.change(literal, "usize", 1-pos)
        t.change(literal, "constant", False)
        t.change(cmp, "operator", "Le")
        t.change(test, "op", "Call")
        t.change(first, "ordinal", 1)
        t.change(second, "ordinal", 3)
        block = b.blocks[b.events[literal]["at"][0]]
        t.reject([(block, "checked_targets", [])], "wrong assertion successor")
        if rest:
            t.change(rest[2], "operator", "Other")
            t.change(rest[0], "type", "u8")
            t.change(rest[1], "type", "u8")
        else:
            t.change(cmp, "usize", 900)
        for z in via:
            if b.events[z]["k"] == "ReferenceLastUse":
                t.change(z, "also_defines", True)


for f, a, b in [("crfix2_repeat_array_slot", 35, 50),
                ("nfix1_neon_p36_element_receiver", 191, 208),
                ("nfix1_receiver_element", 67, 84)]:
    check(f, a)
    check(f, b)
summary()
