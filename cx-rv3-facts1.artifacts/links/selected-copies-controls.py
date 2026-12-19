"""A common payload, two definitions and a reborrow on just one arm."""
from observe_case import Trial, replace, summary
from rv3_link_selected_copies import selected_copies, selection


def check(f, o, n, a):
    t = Trial(selected_copies, f, o, n)
    b, d = t.b, t.d
    ids, refs, _ = t.claim
    l, app, test, j, r, k, parts = selection(b, a)
    assert n in ids and len(refs) == 7
    for h, (pos, *cuts) in enumerate(refs):
        m = d.marks[pos]
        if h in (0, 2, 3):
            t.detach(h)
            for attr, val in [("end", 999), ("role", "title"), ("symbols", ("other", "wrong"))]:
                t.reject([(d.marks, pos, replace(m, **{attr: val}))], attr)
            key = b.by_target[pos].m.binding
            t.reject([(d.tokens, m.handle, d.tokens[m.handle]-{(key.start, key.stop)})], "definition token")
            if m.handle not in d.chosen:
                other = next(y for y in d.declared[m.handle] if y != key)
                token = tuple(b.site(parts[h//3][0])["span"])
                swapped = [q[:5]+(other.start, other.stop)+q[7:] if q[:2] == token else q for q in d.hir["use"]]
                t.reject([(d.hir, "use", swapped)], "wrong arm binding")
        for style, (p, width) in enumerate(cuts):
            for cue, text in b.by_target[pos].words[style][p:p+width]:
                for old in (cue, text):
                    if old:
                        words = list(m.words)
                        words[style] = words[style].replace(old, "Something else.")
                        t.reject([(d.marks, pos, replace(m, words=words))], "words " + str(style))
    for key in ("definition", "argument", "initializer", "use", "leg", "binding"):
        t.reject([(d.hir, key, [])], key)
    block = b.blocks[b.events[test]["at"][0]]
    t.reject([(block, "switch", [])], "switch")
    t.reject([(block, "otherwise", block["switch"][0][1])], "default edge")
    t.change(test, "op", "Use")
    t.change(test, "ordinal", 2)
    for side, (read, put, start) in enumerate(parts):
        handle = d.marks[refs[3*side][0]].handle
        token = tuple(b.site(read)["span"])
        t.reject([(d.tokens, handle, d.tokens[handle]-{token})], "use token")
        t.change(start, "type", "Other")
        t.change(read, "place", b.events[parts[1-side][0]]["place"])
        t.change(read, "copy_type", False)
        t.change(read, "ordinal", 1)
        t.change(read, "type", "&Other")
        t.change(put, "type", "Other")
        t.change(put, "op", "Cast")
    t.change(a, "aggregate", dict(b.events[a]["aggregate"], variant=0))
    t.change(a, "aggregate", dict(b.events[a]["aggregate"], name="Other"))
    t.change(a, "type", "Other")
    t.change(j, "ordinal", 1)
    t.change(j, "move_out", [])
    t.change(j, "copy_type", False)
    t.change(j, "type", "Other")
    t.change(k, "type", "&Other")
    t.change(r, "kind", "Mut { kind: Default }")
    t.change(r, "place", b.events[parts[1][0]]["place"])
    t.change(r, "store", b.events[parts[1][1]]["place"])
    t.reject([(b.v[l], "copy_type", False)], "payload type")
    t.reject([(b.raw["inferred" if b.events[r]["loan"] is None else "indexed"], str(b.events[r]["region"]), "")], "live region")


for n in (15, 22):
    check("ctor_cond_ref_value_1472", 3, n, 31)
for n in (24, 20):
    check("ctor_cond_ref_value_1472", 5, n, 27)
check("branch_local_ref_value_1453", 3, 227, 242)
check("branch_local_ref_value_1453", 3, 243, 242)
check("ctor_cond_holder_1457", 3, 181, 193)
summary()
