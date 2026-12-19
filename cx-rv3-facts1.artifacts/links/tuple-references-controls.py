"""Same lender, same row, swapped arms and exact receiving members."""
from observe_case import Trial, only, replace, summary
from rv3_link_tuple_references import tuple_references
from rv3_receipts import inputs
from rv3_transfers import using


def check(prog, owner, pin):
    trial = Trial(tuple_references, prog, owner, pin)
    b, d = trial.b, trial.d
    ids, hits, _ = trial.claim
    local = b.events[using(b, pin)]["place"]["local"]
    starts = b.defs[local]
    for h, (pos, *bounds) in enumerate(hits):
        trial.detach(h)
        m = d.marks[pos]
        for key, val in [("end", 9999), ("role", "title"), ("symbols", ("other", "")),
                         ("endpoints", ("absent", None))]:
            trial.reject([(d.marks, pos, replace(m, **{key: val}))], key)
        for style, (start, size) in enumerate(bounds):
            seq = b.by_target[pos].words[style]
            words = list(m.words)
            for cue, text in seq[start:start+size]:
                if cue:
                    words[style] = m.words[style].replace(cue, "On this path, ")
                    trial.reject([(d.marks, pos, replace(m, words=words))], "path " + str(style))
                words[style] = m.words[style].replace(text, "Another value.")
                trial.reject([(d.marks, pos, replace(m, words=words))], "words " + str(style))
    for k in ["initializer", "definition", "product_expr", "use", "address", "member_expr"]:
        trial.reject([(d.hir, k, [])], k)
    if len(starts) == 2:
        trial.reject([(d.hir, "leg", [])], "conditional")
        trial.reject([(d.hir, "leg", d.hir["leg"] * 2)], "ambiguous")
    dots = [d.marks[pos] for pos, *_ in hits if d.marks[pos].role == "dot"]
    if len(dots) == 2:
        pos = hits[0][0]
        m = d.marks[pos]
        trial.reject([(d.marks, pos, replace(m, endpoints=(m.endpoints[0], dots[1].handle),
                                             symbols=(m.symbols[0], dots[1].symbols[0])))], "other endpoint")
    for j in b.users[local]:
        e = b.events[j]
        a = only(b.peers(e["at"], "Assignment"))
        v = b.v[b.events[a]["place"]["local"]]
        trial.reject([(v["pattern"], "span", [0, 1])], "other pair")
        trial.change(j, "type", "u8")
        trial.change(a, "type", "u8")
        trial.change(j, "copy_type", not e["copy_type"])
        trial.change(j, "place", dict(local=local, projection=[dict(field=1-int(e["fields"][0]))]))
        trial.change(j, "fields", ["4"])
        if e["move_out"]:
            trial.change(j, "move_out", [])
    for i in starts:
        shape = b.events[i]["aggregate"]
        trial.change(i, "aggregate", dict(shape, arity=3))
        trial.change(i, "aggregate", dict(shape, constants=[0]))
        trial.change(i, "type", "Other")
        args = inputs(b, i)
        if len(args) == 2:
            a, z = [only(e for e in b.raw["events"] if e == b.events[j]) for j in args.values()]
            trial.reject([(a, "ordinal", 1), (z, "ordinal", 0)], "exchanged members")
        for j in args.values():
            e = b.events[j]
            k = b.definition(j)
            q = only(b.peers(b.events[k]["at"], "Borrow"))
            w = b.events[q]
            trial.change(j, "move_out", [])
            trial.change(j, "copy_type", not e["copy_type"])
            trial.change(j, "ordinal", 3)
            trial.change(j, "type", "Other")
            trial.change(k, "auto_ref", True)
            trial.change(k, "type", "Other")
            trial.change(q, "kind", "Other")
            trial.change(q, "store", dict(w["store"], projection=[dict(field=1)]))
            trial.reject([(b.raw["indexed"], str(w["region"]), "")], "region")


check("rv3_owner_lines_1852", 11, 22)
check("two_refs_tuple", 4, 8)
check("branch_destructure_lenders_1405", 6, 119)
check("literal_elem_binding_1281", 10, 6)
summary()
