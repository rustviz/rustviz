"""Ref patterns require the complete projection, typed loan, arrow and recipient."""
from observe_case import Trial, only, replace, summary
from rv3_link_o_projections import creation, measured, view
from rv3_link_o_refpatterns import run
from rv3_paths import outcomes


def trial(name, owner, n, kind, guarded=False):
    reason = "borrow of " + kind + " projection into " + ("guarded binding" if guarded else "binding")
    x = Trial(run, name, owner, n, expect=reason)
    b = x.b
    e = b.events[n]
    a, l, k, use, written = creation(b, n)
    assert not use and not written
    p = e["place"]
    path = p["projection"]
    x.change(a, "auto_ref", True)
    x.change(a, "op", "Use")
    x.change(a, "type", "&mut ()")
    x.change(a, "successor", [0, 0])
    x.change(n, "fields", ["other"])
    x.change(n, "store", dict(local=0, projection=[]))
    x.change(n, "kind", "Mut { kind: Default }" if e["kind"] == "Shared" else "Shared")
    x.change(n, "place", dict(local=l, projection=path[:-1]))
    x.reject([(b.v[k], "ref", False)], "not a reference")
    x.reject([(b.v[k], "guard_ref", True)], "guard view")
    x.reject([(b.v[k], "user", False)], "anonymous")
    if path[0] == "deref":
        x.reject([(b.v[l], "ref", False)], "no referent")
    if e["loan"] is None:
        regions = "inferred"
        x.reject([(b.v[l], "immutable_ref", False)], "not shared")
    else:
        regions = "indexed"
        x.change(n, "loan", 999999)
        x.reject([(x.raw["loans"][e["loan"]], "place", dict(local=l, projection=[]))], "other loan")
    x.reject([(x.raw[regions], str(e["region"]), "")], regions)
    for j in (0, 1):
        x.detach(j)
        x.wording("mutable", "shared", j)
        m = x.claim[1][j][0]
        mark = x.d.marks[m]
        for edit in (dict(role="line"), dict(end=mark.end+1), dict(words=[s+" "+s for s in mark.words])):
            x.reject([(x.d.marks, m, replace(mark, **edit))], next(iter(edit)))
        if not j:
            source, dest = (b.binding(mark, h) for h in mark.endpoints)
            for attr in ("endpoints", "symbols"):
                x.reject([(x.d.marks, m, replace(mark, **{attr: getattr(mark, attr)[::-1]}))], attr)
    hir = x.d.hir
    for key in (source, dest):
        for item in ("definition", "binding"):
            x.reject([(hir, item, [h for h in hir[item] if h[:2] != (key.start, key.stop)])], item)
    x.reject([(hir, "use", [u for u in hir["use"] if u[5:7] != (source.start, source.stop)])], "source use")
    if guarded:
        loan, store, alias = view(b, a, dest)
        x.change(loan, "place", dict(local=l, projection=[]))
        x.change(store, "op", "Use")
        x.reject([(b.v[b.events[alias]["place"]["local"]], "guard_ref", False)], "guard view lost")
        x.reject([(hir, "guard", [])], "guard removed")
    x.reject([(b.v[k]["pattern"], "span", [0, 1])], "different pattern")
    x.reject([(b.v[k], "immutable_ref", not b.v[k]["immutable_ref"])], "binding kind")
    x.reject([(b.site(n), "macros", [["other", "print"]])], "expanded")
    if e["kind"] != "Shared" and path[0] != "deref":
        x.reject([(hir, "editable", [])], "not editable")
    if kind in ("ref mut pattern", "nested variant pattern"):
        x.reject([(hir, "case", [])], "case table")
        x.reject([(hir, "payload", [])], "payload table")
        gates = [c for c in outcomes(b, e["at"][0]) if c[0] == "variant"
                 and b.events[c[4]]["input"]["local"] == l]
        assert len(gates) == (2 if kind == "nested variant pattern" else 1)
        for case in gates:
            j = case[4]
            x.change(j, "input", dict(local=0, projection=[]))
            x.change(j, "op", "Use")
            x.reject([(b.blocks[case[2]], "checked_targets", [])], "unchecked edge")
            variant = only(v for v in b.events[j]["variants"] if v["name"] == case[1])
            for field, value in (("arity", 9), ("name", "other"), ("index", 77)):
                x.reject([(variant, field, value)], field)
        if len(gates) == 2:
            x.reject([(path[0], "downcast", 77)], "outer variant")
            x.reject([(path[2], "downcast", 77)], "inner variant")
            x.reject([(path[1], "field", 1)], "outer field")
            x.reject([(path[3], "field", 1)], "inner field")
            x.change(gates[1][4], "input", dict(local=l, projection=[]))
        return x
    slot = path[-1]
    if "constant_index" in slot:
        part = slot["constant_index"]
        x.reject([(part, "offset", part["offset"] + 1)], "offset")
        x.reject([(part, "min_length", part["min_length"] + 1)], "minimum")
        count = part["min_length"]
    else:
        part = slot["subslice"]
        count = part["from"] + part["to"]
        for field in ("from", "to"):
            x.reject([(part, field, part[field] + 1)], field)
    x.reject([(part, "from_end", not part["from_end"])], "direction")
    x.reject([(b.v[l], "ty", "&[()]")], "element type")
    if kind == "fixed array pattern":
        x.reject([(b.v[l], "ty", "[std::string::String; 3]")], "array width")
        return x
    access = n
    if not b.v[l]["immutable_ref"]:
        prior = [u for u in b.users[l] if b.events[u]["at"][0] == e["at"][0]
                 and b.events[u]["at"][1] < e["at"][1]]
        access = min(prior, key=lambda j: b.events[j]["at"][1])
        for j in prior:
            old = b.events[j]
            x.change(j, "kind", "Shared")
            x.change(j, "place", e["place"])
            x.change(creation(b, j)[0], "op", "Use")
            x.reject([(b.v[old["store"]["local"]]["pattern"], "span", [0, 1])], "other split")
    via = measured(b, access, count)
    x.change(via[1], "operator", "Lt")
    x.change(via[3], "usize", count + 1)
    meta = only(j for j in via if b.events[j].get("operator") == "PtrMetadata")
    x.change(meta, "operator", "Len")
    x.change(via[-1], "place" if b.v[l]["immutable_ref"] else "input", dict(local=0, projection=[]))
    return x


for n in (9, 11):
    case = trial("aggregate_hold_end_1941", 26, n, "fixed array pattern")
    case.wording("data[0]" if n == 9 else "data[1]", "data[2]", 0)
trial("combos/enum_mixed_ref_mut_and_move_fields", 9, 5, "ref mut pattern").wording("Packet", "Other", 0)
trial("combos/enum_ref_mut_forbidden_in_guard_allowed_in_body", 9, 5, "ref mut pattern", guarded=True)
trial("match_ref_mut_guard_last_use", 3, 9, "ref mut pattern", guarded=True)
trial("combos/list_iterative_drop_mem_replace", 12, 15, "ref mut pattern").wording("second field", "first field", 0)
trial("shapes/v13b_f20_ref_mut_binding_enum", 10, 7, "ref mut pattern")
trial("rv3_1957_shared_payload_swap", 24, 26, "nested variant pattern").wording("One", "Empty", 0)
trial("shapes/cr_n18_nested_enum", 3, 11, "nested variant pattern").wording("Ok", "Err", 0)
trial("shapes/cr_n18b_nested_payload_call", 4, 36, "nested variant pattern").wording("Some", "None", 0)
trial("combos/slice_pat_at_rest_mut_split", 3, 20, "slice pattern").wording("last 1", "last 2", 0)
trial("combos/slice_pat_at_rest_mut_split", 3, 22, "slice pattern").wording("last element", "first element", 0)
trial("combos/slice_pat_in_loop_reborrows_mut_windows", 3, 18, "slice pattern")
trial("nfix1_neon_p36_element_receiver", 3, 65, "slice pattern")
trial("crfix2_slice_from_end", 3, 17, "slice pattern")
trial("crfix2_slice_from_end", 4, 19, "slice pattern").wording("element 2", "element 1", 0)
summary()
