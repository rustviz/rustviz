"""A written argument and a receiver may activate at the same instruction."""
from observe_case import Trial, only, replace, summary
from rv3_inventory import loc
from rv3_link_reborrow_arguments import prepared, reborrow_arguments


def check(f, o, i, n):
    t = Trial(reborrow_arguments, f, o, n)
    b, d = t.b, t.d
    ids, refs, _ = t.claim
    cuts, via = prepared(b, i)
    assert len(refs) == 2 and ids == cuts
    _, a, k, m = cuts
    q = b.events[i]
    l = q["place"]["local"]
    slot = q["store"]["local"]
    for r, (pos, *spans) in enumerate(refs):
        t.detach(r)
        hit = b.by_target[pos]
        mark = d.marks[pos]
        for prop, val in [("end", 999), ("role", "title"), ("symbols", ("wrong", "")),
                          ("endpoints", ("wrong", None))]:
            t.reject([(d.marks, pos, replace(mark, **{prop: val}))], prop)
        for style, seq in enumerate(hit.words):
            assert spans[style] == [0, len(seq)]
            for cue, text in seq:
                edited = list(mark.words)
                edited[style] = edited[style].replace(text, "Another thing.")
                t.reject([(d.marks, pos, replace(mark, words=edited))], "sentence " + str(style))
            if len(seq) >= 2:
                edited = list(mark.words)
                edited[style] = " ".join(h+s for h, s in reversed(seq))
                t.reject([(d.marks, pos, replace(mark, words=edited))], "borrow order")
        if q["fields"]:
            assert hit.words[0][0][0] == "When c is true, "
    hit = b.by_target[refs[0][0]]
    key = hit.m.binding
    h = only(h for h, col in d.columns.items() if col == b.root(l) and b.binding(hit.m, h) == key)
    x, z = b.site(i)["span"]
    tokens = [(h, (key.start, key.stop))]
    if q["fields"]:
        tokens.extend([(h, (x, z-2)), (hit.m.handle, (z-1, z))])
        t.change(i, "fields", ["different"])
        t.reject([(d.hir, "field", [])], "field")
        both = [(d.marks, pos, replace(d.marks[pos], words=[s.replace("true", "false")
                 for s in d.marks[pos].words])) for pos, *_ in refs]
        t.reject(both, "wrong path on both")
    else:
        tokens.append((h, (x, z)))
        t.reject([(b.v[l], "immutable_ref", True)], "immutable lender")
        t.change(via[-2], "also_defines", True)
    for handle, token in tokens:
        t.reject([(d.tokens, handle, d.tokens[handle]-{token})], "source token")
    for collection in ("use", "argument", "application"):
        t.reject([(d.hir, collection, [])], collection)
    t.change(i, "kind", "Shared")
    t.change(a, "auto_ref", False)
    t.change(a, "type", "Other")
    t.change(a, "op", "Use")
    t.change(a, "unsize_slice", True)
    t.change(m, "copy_type", True)
    t.change(m, "op", "Use")
    t.change(m, "ordinal", 3-b.events[m]["ordinal"])
    t.change(m, "move_out", [])
    t.change(m, "type", "Other")
    t.change(k, "place", dict(local=0, projection=[]))
    loan = b.raw["loans"][q["loan"]]
    t.reject([(loan, "activate", q["at"])], "other activation")
    t.reject([(loan, "store", dict(local=0, projection=[]))], "other destination")
    t.reject([(b.v[slot], "immutable_ref", True)], "slot type")
    t.reject([(b.raw["indexed"], str(q["region"]), loc(q["at"]))], "not live at call")
    block = b.blocks[b.events[m]["at"][0]]
    t.reject([(block, "call_source", "OverloadedOperator")], "call source")
    t.reject([(block["arguments"][b.events[m]["ordinal"]-1], "span", [0, 1])], "written argument")
    if block.get("callee"):
        t.reject([(block, "callee", "wrong")], "callee")
    else:
        t.change(via[0], "copy_type", False)
        t.change(via[1], "type", "fn()")
        t.change(via[2], "ordinal", 7)
    if block.get("method"):
        t.reject([(block, "method", False)], "method")
        t.change(via[2], "move_out", [])
        t.change(via[3], "loan", q["loan"])
        t.change(via[4], "unit", False)
        t.change(via[4], "successor", [0, 0])
    else:
        t.reject([(block, "targets", [[0, 0]])], "normal successor")


check("stored_ref_var_arg_960", 5, 8, 8)
check("stored_borrow_holder_moved_990", 5, 8, 14)
check("stored_borrow_end_in_arms_997", 5, 8, 9)
check("known_bugs/1664_stored_reference_slot", 3, 16, 1)
check("rv3_issues/1664_mut_ref_var_stored_via_binding", 3, 16, 17)
check("unwind_paths_1884", 5, 3, 3)
check("unwind_paths_1884", 11, 6, 15)
check("diverging_field_holder_1884", 7, 16, 0)
summary()
