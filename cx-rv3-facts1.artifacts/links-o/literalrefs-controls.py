"""A named receipt, an ordinal in a fresh product and the independently checked end."""
import sys

from observe_case import Body, Trial, base, counts, only, pointer_targets, rb, replace, summary
from rv3_calls import call
from rv3_link_o_literalrefs import pattern, run


def check(name, owner, i, end=None):
    n = i if end is None else end
    reason = "pattern borrows a temporary component" if n == i else "temporary component loan ends on return"
    x = Trial(run, name, owner, n, expect=reason)
    b, d = x.b, x.d
    p, a, decl, field = pattern(b, i)
    l, j = p.local, p.event
    q = b.events[i]
    s = q["store"]["local"]
    v, w = b.v[l], b.v[s]
    keys, hits, _ = x.claim
    assert keys == (n,) and len(hits) == 2 + int(n != i) + int(v["needs_drop"])
    start = int(n != i)
    x.wording(field.removeprefix("the "), "other part", start)
    x.wording("immutable", "mutable", start + 1)
    if v["needs_drop"]:
        x.wording("temporary", "place", start + 2)
    for ix, (pos, *_) in enumerate(hits):
        x.detach(ix)
        m = d.marks[pos]
        x.reject([(d.marks, pos, replace(m, role="arrow"))], "mark role")
        x.reject([(d.marks, pos, replace(m, endpoints=m.endpoints[::-1]))], "mark endpoints")
    target = b.by_target[hits[start + 1][0]].m
    key = target.binding
    x.reject([(d.declared, target.handle, [])], "recipient declaration")
    x.reject([(d.tokens, target.handle, d.tokens[target.handle] - {(key.start, key.stop)})], "recipient token")
    for k in ("initializer", "product_expr", "member_expr", "binding", "definition"):
        x.reject([(d.hir, k, [])], "missing " + k)
        x.reject([(d.hir, k, d.hir[k] * 2)], "ambiguous " + k)
    x.reject([(d.by_definition, (b.body, key.start, key.stop), None)], "recipient key")
    x.reject([(w, "ref", False)], "holder type")
    # A guard can insert a GuardView before the selected LoanEnd. Check
    # the original loan after reconstruction, including its issue.
    assert not w["guard_ref"]
    w["guard_ref"] = True
    try:
        moved = x.read()
        points = [h for h in moved.kind["Borrow"] + moved.kind["LoanEnd"]
                  if moved.events[h]["loan"] == q["loan"]]
        assert {moved.events[h]["k"] for h in points} == {"Borrow", "LoanEnd"}
        assert all(not moved.reasons[h] for h in points)
        counts["guard binding"] += 1
    finally:
        w["guard_ref"] = False
    x.reject([(w["pattern"], "span", [0, 1])], "other pattern")
    x.reject([(v, "needs_drop", not v["needs_drop"])], "temporary type")
    x.reject([(v, "user", True)], "named lender")
    x.reject([(b.site(i), "macros", ["m!"])], "pattern origin")
    x.reject([(b.site(j), "macros", ["m!"])], "product origin")
    x.change(j, "type", "Other")
    x.change(j, "op", "Use")
    x.change(j, "successor", [0, 0])
    x.change(j, "aggregate", dict(p.shape, arity=p.shape["arity"] + 1))
    x.change(i, "kind", "Mut { kind: Default }")
    x.change(i, "loan", 99999)
    x.change(i, "region", 99999)
    x.change(i, "fields", ["other"])
    x.change(i, "store", dict(local=0, projection=[]))
    x.change(a, "op", "Use")
    x.change(a, "auto_ref", True)
    x.change(a, "type", "&Other")
    x.reject([(b.raw["indexed"], str(q["region"]), "")], "missing issue region")
    loan = b.raw["loans"][q["loan"]]
    x.reject([(loan, "place", q["store"])], "other loan")
    raw = only(e for e in b.raw["events"] if e == q)
    step = only(q["place"]["projection"])

    def reject(proj, label):
        place = dict(local=l, projection=[proj])
        x.reject([(raw, "place", place), (loan, "place", place)], label)

    if p.shape["kind"] == "array":
        idx = step["constant_index"]
        for change in (dict(from_end=True), dict(offset=1), dict(min_length=99)):
            reject(dict(constant_index=dict(idx, **change)), "other index")
        pos = idx["offset"]
    else:
        pos = step["field"]
        reject(dict(field=1 - pos), "other field")
    if pos in p.operands:
        x.change(p.operands[pos], "ordinal", 999)
        x.change(p.operands[pos], "type", "Other")
    if n != i:
        x.wording("ends", "starts", 0)
        x.wording("created for", "created by", 0)
        c = call(b, n)
        x.change(n, "imaginary", True)
        x.change(n, "place", q["store"])
        x.change(n, "successor", [0, 0])
        x.change(c.result, "successor", [0, 0])
        bb, offset = b.events[n]["successor"]
        table, region = b.raw["indexed"], str(q["region"])
        x.reject([(table, region, table[region] + f" bb{bb}[{offset}]")], "live after return")


check("let_literal_call_temp_1376", 11, 4)
check("let_literal_fresh_elements", 4, 40)
check("let_pattern_literal_unbound_moves", 6, 58)
check("let_pattern_literal_unbound_moves", 6, 112)
check("let_pattern_literal_temp_scopes", 3, 131)
check("field_moves_with_struct_1283", 11, 11, 71)
check("let_literal_fresh_elements", 4, 40, 125)
check("let_pattern_literal_temp_scopes", 3, 131, 189)
check("let_pattern_literal_unbound_moves", 6, 112, 390)
check("rv3_mf2_staging_occurrences", 17, 19, 43)

folder = base / sys.argv[1]
for name, owner, i in (("plain_struct_fields_move_1284", 8, 9), ("tuple_scrutinee_ref_1363", 7, 51),
                       ("combos/temp_ext_tuple_field_extends_whole_tuple", 9, 7), ("basic_match2", 4, 22)):
    d = rb.Drawing(folder, folder / (name + ".rs.z"))
    b = Body(d, d.bodies[owner], list(pointer_targets(d)))
    run(b)
    assert not b.reasons[i]
summary()
