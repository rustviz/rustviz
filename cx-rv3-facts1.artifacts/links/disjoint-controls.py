"""The environment slot and the outer member have independent numbers."""
from dataclasses import replace

from observe_case import Trial, only, summary
from rv3_captures import forwarded
from rv3_link_disjoint import disjoint
from rv3_link_environments import creation, environments


def trial(file, owner, n, *, scrutinee=False):
    x = Trial(environments, file, owner, n)
    b = x.b
    e = b.events[n]
    i = only(b.peers(e["at"], "Assignment"))
    child, inputs = creation(b, i)
    f, steps = disjoint(b, i, child, e["ordinal"], n)
    q = b.events[steps[0]]
    assert x.claim[2].startswith("disjoint field captured")
    for j, (target, *_) in enumerate(x.claim[1]):
        x.detach(j)
        m = x.d.marks[target]
        x.reject([(x.d.marks, target, replace(m, role="title"))], "mark")
        if m.role == "arrow":
            x.reject([(x.d.marks, target, replace(m, symbols=("sibling", m.symbols[1])))],
                     "arrow source")
    x.change(n, "ordinal", len(inputs))
    x.change(n, "copy_type", not e["copy_type"])
    x.change(i, "type", "()")
    x.change(i, "aggregate", dict(b.events[i]["aggregate"], owner=99999))
    x.change(steps[0], "fields", ["other"])
    p = q["place"]
    x.change(steps[0], "place", dict(p, projection=p["projection"][:-1] + [dict(field=9)]))
    x.change(steps[0], "place", dict(p, projection=p["projection"][:-1]))
    if e["k"] == "Move":
        x.change(n, "move_out", [])
    name = only(h for h in child["vars"][1]["names"] if h["place"] == f.place)
    x.reject([(name["source"], "callsite", [0, 1])], "wrong binding")
    x.reject([(name, "name", "different__member")], "debug name")
    x.reject([(name, "place", dict(local=1, projection=[dict(field=77)]))], "hidden receiver place")
    x.reject([(x.d.hir, "use", [])], "missing resolved use")
    x.reject([(x.d.hir, "match" if scrutinee else "field", [])], "missing HIR expression")
    if len(p["projection"]) == 1:
        x.reject([(x.d.members, f.binding, {})], "field table")
    else:
        x.reject([(b.v[p["local"]], "ty", "()")], "wrong pointee")
    if f.by_ref:
        issue, init, _ = steps
        x.change(init, "op", "Cast")
        x.change(issue, "kind", "Mut { kind: TwoPhaseBorrow }")
        x.change(issue, "loan", len(b.raw["loans"]))
        x.change(issue, "store", dict(local=0, projection=[]))
        x.reject([(b.raw["indexed"], str(q["region"]), "")], "dead capture")
    if arg := forwarded(b, i):
        c, sent = arg
        x.change(c.result, "callee", "other")
        x.change(sent, "move_out", [])
        x.change(sent, "ordinal", 0)
    return x


fields = "closure_disjoint_field_capture"
x = trial(fields, 6, 8)
x.wording("p.name", "p.nick", 0)
x.wording("p.name", "p.nick", 1)
trial(fields, 6, 88).wording("q.nick", "q.name")
trial("closure_tuple_element_capture", 3, 8).wording("t.0", "t.1")
x = trial("closure_arg_move_captures", 9, 35)
x.wording("spawn", "map")
x.wording("p.name", "p.nick", 1)
bag = "closure_field_capture_through_ref_1093"
trial(bag, 8, 22).wording("self.n", "self.other")
x = trial(bag, 10, 22)
x.wording("unique", "shared")
assert not x.b.reasons[21]
trial("cursor_for_list_iter_2023", 12, 8).wording("self.next", "self.val")
f = "combos/closure_body_matches_captured_enum_with_or_pat"
for n in (11, 12):
    x = trial(f, 3, n, scrutinee=True)
    x.wording("pair." + str(n - 11), "pair.2", 0)
    x.wording("All fields", "Some fields", 1)
    x.change(23 - n, "move_out", [])
trial("combos/closure_captures_ref_field_by_copy_not_whole_struct", 7, 20).wording("view.slice", "view.count")
trial("combos/closure_captures_field_by_mut_for_destr_assign", 7, 10).wording("p.b", "p.a")
x = trial("combos/ed2024_closure_captures_disjoint_fields_through_nested_box", 6, 14)
x.wording("bb.a", "bb.b")
x.change(11, "place", dict(local=1, projection=["deref", dict(field=0)]))
trial("combos/ed2024_move_closure_copy_field_leaves_noncopy_sibling", 7, 2).wording("Copy", "Move")
trial("rv3_part_loan_titles", 21, 20).wording("s.r", "s.x")
trial("rv3_part_loan_titles", 21, 21).wording("s.x", "s.r")
trial("rv3_issues/1758_closure_two_field_captures", 6, 13).wording("p.a", "p.b", 0)
trial("rv3_issues/1758_closure_two_field_captures", 6, 14).wording("p.b", "p.a", 0)
summary()
