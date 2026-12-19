"""Mutate the written slot, each actual loan and the outer call."""
from observe_case import Trial, only, replace, summary
from rv3_arguments import sole
from rv3_calls import call
from rv3_link_supplied_refs import input_store, supplied_refs


def trial(f, owner, key, slot, goal, *, member=False, nested=False, after=False):
    t = Trial(supplied_refs, f, owner, key)
    b = t.b
    e = b.events[slot]
    a = b.definition(slot)
    i = only(b.peers(e["at"], "Assignment"))
    root = i
    sent = sole(b, root)
    if nested:
        parent = sent
        root = only(b.peers(b.events[parent]["at"], "Assignment"))
        sent = sole(b, root)
        t.change(parent, "move_out", [])
        t.change(parent, "ordinal", 1)
        t.change(root, "aggregate", dict(b.events[root]["aggregate"], fields=["other"]))
    c = call(b, sent)
    src, first, j = input_store(b, slot, a, sent)
    if member:
        assert slot in t.claim[0]
    else:
        assert i in t.claim[0] or root in t.claim[0]
    assert key in t.claim[0]
    for pos, (ix, *_) in enumerate(t.claim[1]):
        if ix in {r[0] for r in t.claim[1][:pos]}:
            continue
        t.detach(pos)
        m = t.d.marks[ix]
        t.reject([(t.d.marks, ix, replace(m, role="call"))], "role")
        t.reject([(t.d.marks, ix, replace(m, symbols=("wrong", "")))], "symbol")
        t.reject([(t.d.tokens, m.handle, set())], "lost code and declaration links")
        for style, (old, new) in enumerate((("provides", "takes"), ("supplies", "misses"))):
            words = list(m.words)
            words[style] = words[style].replace(old, new)
            assert words[style] != m.words[style]
            t.reject([(t.d.marks, ix, replace(m, words=words))], "offer style " + str(style))
    t.wording(goal, "wrong member")
    if after:
        t.wording("both iterators run out", "one call returns")
    if src != j:
        t.wording("for a reborrow", "for a copy")
        t.change(j, "place", dict(b.events[j]["place"], projection=[]))
        t.change(a, "auto_ref", False)
    if not b.events[src]["place"]["projection"]:
        t.reject([(t.d.hir, "address", [])], "missing address")
        t.reject([(t.d.hir, "address", t.d.hir["address"] * 2)], "duplicate address")
    for q in {src, j}:
        record = b.events[q]
        regions = b.raw["inferred" if record["loan"] is None else "indexed"]
        t.reject([(regions, str(record["region"]), "")], "missing region")
        t.change(q, "store", dict(local=0, projection=[]))
        if record["loan"] is not None:
            entry = b.raw["loans"][record["loan"]]
            t.reject([(entry, "place", dict(local=0, projection=[]))], "loan source")
    for q in {a, first}:
        t.change(q, "op", "Cast")
        t.change(q, "type", "Other")
    for q in (slot, sent):
        r = b.events[q]
        t.change(q, "copy_type", not r["copy_type"])
        t.change(q, "move_out", [])
        t.change(q, "ordinal", 11)
        t.change(q, "place", dict(r["place"], projection=[dict(field=0)]))
        t.change(q, "type", "Other")
    s = b.events[i]["aggregate"]
    t.change(i, "aggregate", dict(s, constants=[e["ordinal"]]))
    t.change(i, "type", "Other")
    if s["kind"] == "enum":
        t.change(i, "aggregate", dict(s, variant=0))
    if s["kind"] == "struct":
        t.change(i, "aggregate", dict(s, fields=["other"]*s["arity"]))
    t.change(c.result, "callee", "other")
    t.change(c.result, "successor", [0, 0])
    if c.block.get("lang") == "IntoIterator":
        t.reject([(t.d.hir, "cycle", [])], "missing loop")
    else:
        t.reject([(t.d.hir, "application", [])], "missing call")
    t.reject([(t.d.hir, "use", [])], "missing use")
    for k in (("application", "argument") if tuple(b.site(i)["span"]) in b.applications
              else ("product_expr", "member_expr")):
        t.reject([(t.d.hir, k, [])], "missing " + k)
        t.reject([(t.d.hir, k, t.d.hir[k]*2)], "ambiguous " + k)


it = "aggregate_iterator_controls_agg7"
mut = "for_moved_mut_binding_1511"
trial(it, 16, 7, 18, "element 0", member=True)
trial(it, 16, 17, 19, "element 1")
trial(it, 16, 181, 182, "first field", after=True)
trial(it, 16, 101, 99, "element 0")
trial(mut, 8, 4, 10, "element 0", member=True)
trial(mut, 8, 13, 11, "element 1")
trial("cursor_for_list_iter_2023", 14, 15, 14, "field next", nested=True)
trial("cursor_for_list_iter_2023", 14, 16, 14, "Some value", nested=True)
trial("literal_holds_refs_1433", 3, 331, 331, "iterable", member=True, after=True)
trial("rv3_issues/1790_filtered_b", 3, 4, 4, "filter", member=True)
trial("rv3_issues/1797_aggregate_arg", 6, 20, 22, "xs in pick")
trial("rv3_v2_reference_contents", 14, 37, 37, "pair in component", member=True)
trial("rv3_write_targets", 11, 32, 32, "field reference", member=True)
trial("rv3_call_holder_review", 36, 15, 15, "slot in maybe_replace", member=True)
trial("known_bugs/1823_shared_ref_of_mut_kinds", 5, 34, 36, "second field")
trial("combos/nested_box_holding_ref_struct_dropck_lifetime", 10, 14, 12, "Box::new")
trial("aggregate_operand_loans_1657", 31, 36, 36, "second field", member=True)
summary()
