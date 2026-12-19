"""An address through built-in indirection, its lender and its destination."""
from observe_case import Trial, replace, summary
from rv3_link_o_indirectrefs import initializer, run


def probe(file, body, i, form, change, head=None):
    case = Trial(run, file, body, i, expect=form + " into a named reference")
    b = case.b
    q = b.events[i]
    a, l, k, decl, use = initializer(b, i)
    case.detach(0)
    case.detach(1)
    for j in range(2):
        t = case.claim[1][j][0]
        m = b.by_target[t].m
        case.reject([(case.d.marks, t, replace(m, end=m.end+1))], "end row")
        case.reject([(case.d.marks, t, replace(m, role="title"))], "wrong role")
        case.reject([(case.d.marks, t, replace(m, endpoints=m.endpoints[::-1]))], "directions")
        kind = "immutable" if q["kind"] == "Shared" else "mutable"
        case.wording(kind, "mutable" if kind == "immutable" else "immutable", j)
        if head:
            case.wording(*head, j)
    case.wording(*change, 0)
    case.wording("reference", "value", 1)
    for key in ("definition", "binding", "initializer", "let", "use"):
        case.reject([(case.d.hir, key, [])], "missing " + key)
    case.change(i, "store", dict(local=0, projection=[]))
    case.change(i, "place", dict(local=l, projection=[]))
    if q["loan"] is not None:
        case.change(i, "region", 99999)
    case.change(i, "kind", "Shared" if kind == "mutable" else "Mut { kind: Default }")
    case.change(a, "op", "Use")
    case.change(a, "type", "Other")
    case.change(a, "auto_ref", not b.events[a]["auto_ref"])
    case.reject([(b.site(i), "macros", [["borrow", "outer"]])], "not this expansion")
    case.reject([(b.site(i), "callsite", [0, 1])], "not this address")
    case.reject([(b.v[k]["pattern"], "span", [0, 1])], "other let")
    case.reject([(b.v[k], "user", False)], "temporary holder")
    case.reject([(b.v[l], "ty", "Other")], "unsupported indirection")
    case.reject([(b.blocks[q["at"][0]], "real", False)], "imaginary block")
    if not b.events[a]["auto_ref"]:
        case.reject([(case.d.hir, "address", [])], "missing address")
    if q["loan"] is not None:
        loan = b.raw["loans"][q["loan"]]
        case.reject([(loan, "store", dict(local=0, projection=[]))], "BorrowSet store")
    regions = b.raw["indexed" if q["loan"] is not None else "inferred"]
    case.reject([(regions, str(q["region"]), "")], "missing region")
    steps = q["place"]["projection"]
    if q["fields"]:
        case.reject([(case.d.hir, "field", [])], "missing access")
        case.change(i, "fields", ["other"])
        case.change(i, "place", dict(local=l, projection=[*steps[:-1], dict(field=97)]))
    if len(steps) > 1:
        case.change(i, "place", dict(local=l, projection=steps[1:]))


field = "field borrow through Box"
whole = "borrow through Box"
probe("combos/nested_box_reborrow_disjoint_fields_and_mut_param", 6, 3, field, ("bb.a", "bb.b"))
probe("combos/disjoint_fields_through_nested_box_vs_custom_deref", 20, 15, field, ("bb.b", "bb.a"))
probe("field_through_box_2025", 9, 3, field, ("b.s", "b.x"))
probe("field_through_box_2025", 10, 9, field, ("n.next", "n.val"))
probe("rv3_issues/1762_ref_valued_field_borrows", 10, 1, field, ("b.s", "b.t"))
probe("intj_d36_reference_copy", 3, 39, "implicit reborrow", ("*m", "m"))
probe("combos/reborrow_triggered_by_let_type_annotation", 3, 3, "implicit reborrow", ("*m", "m"))
probe("combos/ret_ref_invariant_mut_vs_covariant_shared_generic", 8, 35, "implicit reborrow", ("*static_s", "static_s"))
probe("p4_reference_segments", 19, 1, "explicit reborrow", ("**slot", "*slot"))
probe("geometry_1907/rv3_1907_1127_18_arrow_along_leg", 6, 76, whole, ("*b", "b"), ("else branch", "then branch"))
probe("known_bugs/1686_box_shared_across_read", 3, 56, whole, ("*b", "b"), ("On each pass", "When flag is false"))
probe("known_bugs/1686_match_unused_ref", 3, 38, whole, ("*b", "b"), ("comparison is false", "comparison is true"))
summary()
