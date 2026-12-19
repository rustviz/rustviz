"""Require every lender and each side of the selected payload assignment."""
from observe_case import Trial, replace, summary
from rv3_link_issuance import starts
from rv3_link_selected_refs import assignment, selected_refs, start


def read(b):
    starts(b)
    selected_refs(b)


def check(f, o, n, put):
    t = Trial(read, f, o, n)
    b = t.b
    h, m, q, j, writers = assignment(b, put)
    seen = set()
    for ix, (target, *spans) in enumerate(t.claim[1]):
        mark = t.d.marks[target]
        if target not in seen:
            t.detach(ix)
            t.reject([(t.d.marks, target, replace(mark, role="call"))], "wrong role")
            t.reject([(t.d.marks, target, replace(mark, symbols=("other", "")))], "symbol")
            t.reject([(t.d.tokens, mark.handle, set())], "no matching token")
            seen.add(target)
        for style, (k, length) in enumerate(spans):
            assert length == 1
            cue, text = b.by_target[target].words[style][k]
            words = list(mark.words)
            words[style] = words[style].replace(cue + text, "Unrelated event.")
            t.reject([(t.d.marks, target, replace(mark, words=words))], "style " + str(style))
    for key in ("operation", "use", "argument"):
        t.reject([(t.d.hir, key, [])], key)
    t.change(put, "op", "Cast")
    t.change(put, "type", "()")
    t.change(q.event, "aggregate", dict(q.shape, variant=0, name="None"))
    t.change(q.event, "type", "()")
    t.change(j, "ordinal", 1)
    for i in (j, m):
        t.change(i, "move_out", [])
        t.change(i, "copy_type", not b.events[i]["copy_type"])
        t.change(i, "type", "()")
        l = b.events[i]["place"]["local"]
        t.reject([(b.v[l]["source"], "span", [1, 2])], "scratch span")
    if len(writers) == 2:
        t.reject([(t.d.hir, "leg", [])], "arms")
    for w in writers:
        s = start(b, put, h, j, w)
        t.change(w, "type", "()")
        t.change(w, "successor", [0, 0])
        if len(writers) == 2:
            block = b.blocks[b.events[w]["at"][0]]
            t.reject([(block, "targets", block["targets"] + [[0, 0]])], "other edge")
        if s.what == "copy":
            t.change(s.read, "move_out", [1])
            t.change(s.read, "copy_type", False)
            continue
        for r in [s.read, *s.indirect[:1]]:
            e = b.events[r]
            regions = t.raw["inferred" if e["loan"] is None else "indexed"]
            t.reject([(regions, str(e["region"]), "")], "region")
            t.change(r, "kind", "Fake")
            t.change(r, "store", dict(local=0, projection=[]))
        t.change(s.start, "type", "()")
    return t


cond = "ctor_cond_assign_holder_1470"
a = check(cond, 3, 66, 68)
a.wording("When c is true", "When c is false", 0)
a.wording("else branch", "then branch", 3)
a.wording("reference to b", "reference to a", 3)
a.wording("Some payload of q", "Some payload of w", 1)
c = check(cond, 4, 59, 72)
c.wording("copy of r2", "copy of r1", 1)
c.wording("r2", "r1", 0)
d = check(cond, 6, 24, 24)
d.wording("requires mut on a", "requires mut on b", 0)
d.wording("mutable reference", "immutable reference", 1)
check(cond, 7, 83, 82)
g = check(cond, 8, 56, 75)
g.wording("i == 0", "i != 0", 2)
s = check("ctor_ref_assign_875", 3, 13, 14)
s.wording("*r", "r", 0)
s.wording("*r", "r", 1)
check("ctor_ref_assign_875", 3, 132, 134)
check("downgraded_ref_into_holder_1570", 9, 16, 16)
check("rv3_facts_review_1854", 26, 66, 69)
summary()
