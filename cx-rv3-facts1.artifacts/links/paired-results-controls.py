"""The two occurrences have the same type, function label and row."""
from observe_case import Trial, only, replace, summary
from rv3_calls import call
from rv3_link_paired_results import paired_results
from rv3_receipts import inputs
from rv3_observe import READS


def check(prog, owner, pin):
    trial = Trial(paired_results, prog, owner, pin)
    b = trial.b
    d = b.d
    i = trial.claim[0][0]
    a = b.events[i]
    l = a["place"]["local"]
    for h, (pos, *bounds) in enumerate(trial.claim[1]):
        trial.detach(h)
        m = d.marks[pos]
        for key, val in [("end", 9999), ("role", "title"), ("symbols", ("other", "")),
                         ("endpoints", ("absent", None))]:
            trial.reject([(d.marks, pos, replace(m, **{key: val}))], key)
        if m.handle:
            trial.reject([(d.marks, pos, replace(m, handle="absent"))], "handle")
        for style, (start, size) in enumerate(bounds):
            seq = b.by_target[pos].words[style]
            for _, sentence in seq[start:start+size]:
                words = list(m.words)
                words[style] = words[style].replace(sentence, "Other value.")
                trial.reject([(d.marks, pos, replace(m, words=words))], "words " + str(style))
            words = list(m.words)
            words[style] = "When ready, " + words[style]
            trial.reject([(d.marks, pos, replace(m, words=words))], "path " + str(style))
    for key in ["member_expr", "product_expr", "argument", "application",
                *(["initializer", "definition"] if l else ["tail"]),
                *(["use"] if owner != 3 else []), *(["field"] if owner == 13 else [])]:
        trial.reject([(d.hir, key, [])], key)
    trial.reject([(d.hir, "member_expr", d.hir["member_expr"] * 2)], "duplicate member")
    trial.change(i, "type", "T")
    trial.change(i, "aggregate", dict(a["aggregate"], constants=[0]))
    trial.change(i, "aggregate", dict(a["aggregate"], arity=3))
    trial.change(i, "place", dict(local=l, projection=[dict(field=0)]))
    slots = inputs(b, i)
    for p, n in slots.items():
        e = b.events[n]
        j = b.definition(n)
        c = call(b, j)
        trial.change(n, "ordinal", 1-p)
        trial.change(n, "place", b.events[slots[1-p]]["place"])
        trial.change(n, "copy_type", not e["copy_type"])
        trial.change(n, "move_out", [])
        trial.change(j, "successor", [0, 0])
        trial.change(j, "arity", 2)
        trial.change(j, "type", "Other")
        trial.reject([(c.block, "callee", "different")], "callee")
        trial.reject([(c.block["arguments"][0], "span", [0, 1])], "argument span")
        gs = [u for u in b.lines[c.written[8]] if u.m.role == "fn"]
        assert len(gs) == 2
        mark = gs[p].m
        trial.reject([(d.tokens, mark.handle, d.tokens[mark.handle] - {c.written[6:8]})], "function token")
        trial.reject([(d.marks, gs[p].target, replace(mark, endpoints=(None, "absent")))], "glyph endpoint")
        if owner != 3:
            arg = c.block["arguments"][0]["span"]
            q = only(z for z in b.kind["Borrow"] if b.site(z)["span"] == arg and b.events[z]["loan"] is not None)
            trial.change(q, "kind", "Mut")
            trial.change(c.args[1], "ordinal", 0)
            anchor = trial.claim[1][p*2][0]
            key = d.marks[anchor].handle
            trial.reject([(d.tokens, key, d.tokens[key] - {tuple(arg)})], "receiver token")
    if l:
        reads = [k for k in b.users[l] if b.events[k]["k"] in READS]
        for j, n in enumerate(reads):
            v = b.events[n]
            trial.change(n, "place", b.events[reads[1-j]]["place"])
            trial.change(n, "ordinal", 1)
            trial.change(n, "copy_type", not v["copy_type"])
            w = only(b.peers(v["at"], "Assignment"))
            slot = b.events[w]["place"]["local"]
            trial.reject([(b.v[slot]["pattern"], "span", [0, 1])], "pattern")
            trial.change(w, "type", "Other")
            if owner != 3:
                assert n not in trial.claim[0] and not b.reasons[n]
            else:
                proj = dict(constant_index=dict(offset=j, from_end=False, min_length=3))
                trial.change(n, "place", dict(local=l, projection=[proj]))


for row in [(13, 10), (14, 55), (16, 33), (18, 31), (18, 181)]:
    check("rv3_mf2_staging_occurrences", *row)
check("slice_destructure", 3, 10)
summary()
