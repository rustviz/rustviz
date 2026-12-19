"""Source, tested arm, enclosing variant, every intermediate store and receipt."""
from observe_case import Trial, only, replace, summary
from rv3_link_variant_refs import variant_refs
from rv3_receipts import inputs


def check(f, o, i, pin, fork=False, multiple=False):
    trial = Trial(variant_refs, f, o, pin)
    b, d = trial.b, trial.d
    ids, hits, _ = trial.claim
    support = b.placements[only(b.reasons[pin])]["via"]
    for h, (pos, *bounds) in enumerate(hits):
        trial.detach(h)
        m = d.marks[pos]
        for key, val in [("end", 9999), ("role", "title"), ("symbols", ("other", "")),
                         ("handle", "absent"), ("endpoints", ("absent", None))]:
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
    for key in ["argument", "application", "use", *(["leg"] if fork else []),
                *(["initializer"] if b.events[i]["op"] == "Aggregate" else []),
                *(["member_expr", "product_expr"] if multiple else [])]:
        trial.reject([(d.hir, key, [])], key)
    for n in dict.fromkeys([*ids, i]):
        e = b.events[n]
        trial.change(n, "type", "Other")
        p = e["place"]
        trial.change(n, "place", dict(p, projection=[dict(field=7)]))
        if e["k"] == "Move":
            trial.change(n, "ordinal", e["ordinal"] + 4)
            trial.change(n, "copy_type", not e["copy_type"])
            trial.change(n, "move_out", [])
            v = b.v[p["local"]]
            trial.reject([(v["source"], "span", [0, 1])], "operand span")
        elif e.get("aggregate"):
            s = e["aggregate"]
            trial.change(n, "aggregate", dict(s, arity=s["arity"] + 1))
            if s["kind"] == "enum":
                trial.change(n, "aggregate", dict(s, variant=1-s["variant"]))
                trial.change(n, "aggregate", dict(s, name="Other"))
            if s["constants"]:
                trial.reject([(d.hir, "literal", [])], "constant")
                trial.change(n, "aggregate", dict(s, constants=[0]))
            operands = inputs(b, n)
            if len(operands) == 2:
                a, z = [only(q for q in b.raw["events"] if q == b.events[k]) for k in operands.values()]
                trial.reject([(a, "ordinal", 1), (z, "ordinal", 0)], "exchanged members")
    for n in set(support) - {i}:
        e = b.events[n]
        if e["k"] == "Borrow":
            trial.change(n, "kind", "Other")
            trial.change(n, "store", dict(e["store"], projection=[dict(field=1)]))
            key = str(e["region"])
            trial.reject([(b.raw["inferred" if e["loan"] is None else "indexed"], key, "")], "region")
        elif e["k"] == "Copy":
            trial.change(n, "copy_type", False)
        elif e["k"] == "Assignment":
            trial.change(n, "type", "Other")


for case in [
        ("aggregate_reborrow_1657", 8, 16, 13, False, True),
        ("arm_binding_value_1327", 9, 16, 14),
        ("cond_holder_moved_1464", 3, 122, 123, True),
        ("ctor_cond_assign_holder_1470", 10, 25, 26, True, True),
        ("ctor_cond_assign_holder_1470", 11, 78, 76, True, True),
        ("ctor_cond_assign_holder_1470", 12, 31, 32, True, True),
        ("ctor_cond_holder_1457", 3, 17, 18, True),
        ("ctor_cond_ref_value_1472", 4, 26, 15, True),
        ("holder_tuple_literal_1459", 5, 78, 73, False, True),
        ("holds_all_literal_arg", 3, 20, 19, False, True),
        ("known_bugs/1662_arm_loan_kinds", 6, 24, 25, True),
        ("known_bugs/1823_shared_ref_of_mut_kinds", 8, 24, 13, True),
        ("known_bugs/1823_shared_ref_of_mut_siblings", 19, 30, 19, True),
        ("rv3_issues/1823_branch_mixed_kinds", 3, 24, 25, True),
        ("tuple_elem_holder_1454", 3, 28, 27, True, True)]:
    check(*case)
summary()
