"""Challenge the specific maker, stored reference, target, guard and region cut."""
from observe_case import Trial, replace, summary
from rv3_borrows import issued, issue_store
from rv3_calls import call
from rv3_end_origins import switch
from rv3_link_o_tempholders import run, source
from rv3_observe import only


def trial(name, owner, i, end=None):
    n = i if end is None else end
    reason = "reference to a fresh temporary" if i == n else "end of a named temporary loan"
    a = Trial(run, name, owner, n, expect=reason)
    b, d = a.b, a.d
    q = b.events[i]
    l, k = q["place"]["local"], q["store"]["local"]
    j, f = issue_store(b, i), only(b.defs[l])
    w = b.events[f]
    a.change(i, "loan", 999999)
    a.change(i, "region", 999999)
    a.change(i, "kind", "Shared" if q["kind"] != "Shared" else "Mut { kind: Default }")
    a.change(i, "place", q["store"])
    a.change(i, "store", dict(local=0, projection=[]))
    a.reject([(b.raw["indexed"], str(q["region"]), "")], "region membership")
    a.reject([(b.raw["loans"][q["loan"]], "at", [0, 0])], "other loan")
    a.reject([(b.v[l], "user", True)], "named maker")
    a.reject([(b.v[l], "needs_drop", not b.v[l]["needs_drop"])], "type glue")
    a.reject([(b.v[k], "ref", False)], "nonreference")
    a.change(j, "op", "Use")
    a.change(j, "type", "&mut Other")
    a.change(f, "op", "Use")
    a.change(f, "type", "Other")
    a.change(f, "successor", [0, 0])
    a.reject([(d.hir, "initializer", [])], "initializer")
    a.reject([(d.hir, "definition", [])], "missing definition")
    if source(b, i):
        a.reject([(d.hir, "binding", [])], "missing binding")
        a.change(j, "auto_ref", True)
    if q["place"]["projection"]:
        a.change(i, "fields", ["absent"])
        place = dict(local=l, projection=[{"field": 18}])
        a.reject([(q, "place", place), (a.raw["loans"][q["loan"]], "place", place)], "projection")
    if w["op"] == "Call":
        a.reject([(d.hir, "application", [])], "application")
        a.reject([(call(b, f).block, "call_source", "OverloadedOperator")], "call source")
        a.change(f, "callee", "other")
    else:
        a.reject([(d.hir, "address", [])], "no borrowing expression")
        if w["op"] == "Aggregate":
            a.change(f, "aggregate", dict(w["aggregate"], arity=999))
            if q["place"]["projection"]:
                a.reject([(d.hir, "field", [])], "field access")
        else:
            a.change(issued(b, f), "store", q["store"])
            a.reject([(d.hir, "use", [])], "lost resolution")
    for pos, (z, *_) in enumerate(a.claim[1]):
        a.detach(pos)
        m = d.marks[z]
        a.reject([(d.marks, z, replace(m, role="line"))], "role")
        a.reject([(d.marks, z, replace(m, words=[v + " " + v for v in m.words]))], "duplicate")
    first = int(end is not None)
    a.wording("mutable", "unique", first)
    a.wording("reference", "value", first + 1)
    if end is not None:
        e = b.events[n]
        a.change(n, "place", q["store"])
        a.change(n, "successor", [0, 0])
        a.change(n, "imaginary", True)
        a.reject([(b.raw, "region_exits", [x for x in b.raw["region_exits"]
                                           if x != [e["successor"], e["loan"]]])], "no region exit")
        a.wording("created for ", "created for another ", 0)
        a.wording(" ends", " continues", 0)
        if switch(b, n):
            block = b.blocks[e["at"][0]]
            a.reject([(block, "checked_targets", [])], "missing edge")
            a.reject([(block, "tested", q["store"])], "other test")
        elif c := call(b, n):
            a.change(c.result, "callee", "different")
    return a


trial("borrow_nodrop_referent", 5, 17).wording("temporary value", "temporary array", 0)
trial("borrow_nodrop_referent", 5, 17, 19)
trial("borrow_nodrop_referent", 5, 21, 23).wording("String::from", "String::new", 0)
trial("known_bugs/1131_mut_ref_to_temp_ref", 3, 3, 46).wording("reference to x", "reference to y", 1)
trial("mut_ref_to_shared_temp_1131", 7, 4)
trial("let_ref_temporary_value", 8, 6, 95).wording("push", "clone", 0)
trial("let_ref_temporary_value", 8, 11).wording("field name", "field id", 0)
trial("let_ref_temporary_value", 8, 11, 77)
trial("rv3_temporary_places", 10, 3, 15).wording("a is true", "a is false", 0)
a = trial("rv3_temporary_places", 10, 3, 22)
for other in ("a is true and ", "", "b is false and "):
    a.wording("a is false and ", other, 0)
a.wording("first field", "second field", 1)
a = trial("combos/extended_temp_mut_borrow_in_loop_recreated_each_iter", 8, 25, 42)
a.wording("On each pass, ", "", 0)
a.wording("On each pass, ", "On this path, ", 1)
trial("combos/enum_temp_extension_vs_match_scrutinee", 9, 4, 8).wording("Empty arm", "Text arm", 0)
trial("combos/enum_temp_extension_vs_match_scrutinee", 9, 4, 25).wording("Text arm", "Empty arm", 0)
trial("combos/temp_ext_tuple_field_extends_whole_tuple", 9, 7, 11).wording("first field", "second field", 0)
trial("combos/temp_ext_survives_shadowing_of_ref", 9, 7, 19).wording("r₂", "r", 0)
summary()
