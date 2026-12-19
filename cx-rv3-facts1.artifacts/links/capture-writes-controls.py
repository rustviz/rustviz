"""Mutate both bodies independently, while keeping the other receipt fixed."""
from observe_case import Trial, only, replace, summary
from rv3_link_capture_writes import capture_writes, construction, destination, resolve
from rv3_inventory import loc


def one(f, owner, i, word, other):
    t = Trial(capture_writes, f, owner, i)
    b = t.b
    built = construction(b)
    a, ctor, operands = built
    op, ids = destination(b, i)
    key, parent, borrowed, behind, member = resolve(b, i, op, built)
    assert set(ids) == set(t.claim[0])
    t.detach(0)
    t.wording("Inside the closure", "Outside the closure", 0)
    t.wording(word, other, 0)
    hit = t.claim[1][0][0]
    mark = t.d.marks[hit]
    t.reject([(t.d.marks, hit, replace(mark, endpoints=("other", None)))], "endpoint")
    t.reject([(t.d.marks, hit, replace(mark, role="arrow"))], "role")
    for name in ("use", "operation", "closure"):
        t.reject([(t.d.hir, name, [])], name)
    if member or "." in mark.column:
        t.reject([(t.d.hir, "field", [])], "HIR field")
    handle = only(h for h, k in t.d.chosen.items() if key == k and t.d.columns[h] == key.name)
    for span in ((key.start, key.stop), only(r[:2] for r in t.d.hir["use"]
                  if r[5:7] == (key.start, key.stop) and op[6] <= r[0] < r[1] <= op[7])):
        t.reject([(t.d.tokens, handle, t.d.tokens[handle] - {span})], "base token")
    t.reject([(b.v[1], "names", [])], "receiver debug")
    t.reject([(b.v[1], "ty", "&usize")], "closure type")
    path = b.events[i]["place"]["projection"]
    fld = path[int(b.v[1]["ref"])]["field"]
    debug = only(v for v in b.v[1]["names"] if {"field": fld} in v["place"]["projection"])
    t.reject([(debug, "name", "other")], "debug member")
    t.reject([(debug["place"], "projection", [{"field": 98}])], "debug slot")
    t.change(i, "place", dict(local=1, projection=[{"field": 99}]))
    t.change(i, "op", "Aggregate")
    for k in ids[1:]:
        if b.events[k]["k"] == "Move":
            t.change(k, "move_out", [])
            t.change(k, "place", dict(local=b.events[k]["place"]["local"], projection=[dict(field=1)]))
        else:
            t.reject([(b.v[1], "ref", False)], "missing referent base")
    def raw(n):
        return only(r for r in a.raw["events"] if r == a.events[n])
    agg = raw(ctor)["aggregate"]
    t.reject([(agg, "owner", 9999)], "different closure")
    t.reject([(agg, "arity", agg["arity"]+1)], "arity")
    operand = raw(operands[fld])
    t.reject([(operand, "ordinal", 9)], "different field")
    t.reject([(operand, "type", "bool")], "operand type")
    if operand["move_out"]:
        t.reject([(operand, "move_out", [])], "capture move")
    if borrowed:
        q = raw(parent)
        t.reject([(q, "place", dict(local=0, projection=[]))], "other lender")
        t.reject([(q, "kind", "Shared")], "immutable capture")
        t.reject([(a.raw["loans"][q["loan"]], "kind", "Shared")], "loan disagrees")
        t.reject([(a.raw["indexed"], str(q["region"]), loc(q["at"])+"}")], "capture outlives loan")
        t.reject([(raw(a.definition(operands[fld])), "op", "Use")], "missing capture borrow")
        if q["fields"]:
            t.reject([(q, "fields", ["other"])], "other field")
    if behind:
        t.wording("behind", "next to", 0)


pair = "combos/closure_captures_field_by_mut_for_destr_assign"
one(pair, 8, 14, "p.a", "p.b")
one(pair, 8, 19, "p.b", "p.a")
one("closure_field_capture_through_ref_1093", 11, 8, "self.n", "self.other")
one("alias_d_slot_capture", 6, 5, "*m", "m")
one("borrow_wording_review_1909", 41, 5, "captured *p", "captured p")
one("cursor_for_list_iter_2023", 13, 7, "self.next", "self")
one("rv3_capture_body_writes", 6, 6, "captured r", "captured t")
one("rv3_capture_body_writes", 7, 6, "captured owned", "captured r")
one("rv3_part_loan_titles", 22, 10, "captured s.r", "captured s.x")
one("rv3_issues/1716_closure_unique_capture_of_struct", 4, 51, "field r", "field t")
one("known_bugs/1627_closure_unique_capture", 7, 47, "captured r", "captured s")
one("rv3_call_holder_review", 55, 4, "captured x", "captured y")
summary()
