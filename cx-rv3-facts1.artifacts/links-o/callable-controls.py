"""Check the receiver slot, tuple packing, target use, capture and return."""
import sys

from observe_case import Body, Trial, base, only, pointer_targets, rb, replace, summary
from rv3_arguments import sole
from rv3_borrows import issue_store, loan_key
from rv3_calls import call
from rv3_captures import closure_at
from rv3_link_o_callable import invocation, run
from rv3_observe import READS

initial = "reference supplied to callable"
finish = "callable receiver loan ends"
captured = "captured loan ends on invocation return"


def check(path, owner, n, reason, word):
    x = Trial(run, path, owner, n, expect=reason)
    b = x.b
    e = b.events[n]
    c = call(b, sole(b, issue_store(b, n))) if e["k"] == "Borrow" else call(b, n)
    i, (_, a, first, pack, second, site) = invocation(b, c.result)
    q = b.events[i]
    target = x.claim[1][0][0]
    m = b.by_target[target].m
    x.detach(0)
    x.wording(word, "other", 0)
    for key, v in (("role", "title"), ("end", m.end + 1), ("endpoints", m.endpoints[::-1]),
                   ("words", [s + " " + s for s in m.words])):
        x.reject([(x.d.marks, target, replace(m, **{key: v}))], key)
    if m.lane:
        x.reject([(x.d.marks, target, replace(m, lane=""))], "lost branch")
    x.reject([(x.d.hir, "definition", [])], "no HIR definition")
    x.reject([(b.site(i), "span", [0, 1])], "not the callable expression")
    x.reject([(c.block["arguments"][0], "span", [0, 1])], "wrong receiver")
    x.reject([(c.block, "call_source", "OverloadedOperator")], "different call source")
    x.change(site, "callable", "FnOnce")
    x.change(site, "callee", "std::ops::FnOnce::call_once")
    x.change(site, "arity", 1)
    x.change(first, "ordinal", 0)
    x.change(second, "ordinal", 0)
    x.change(first, "copy_type", not b.events[first]["copy_type"])
    x.change(pack, "op", "Use")
    x.change(a, "op", "Use")
    x.change(a, "auto_ref", False)
    x.change(a, "type", "&Other")
    x.change(i, "store", dict(local=0, projection=[]))
    x.change(i, "kind", "Mut { kind: Default }" if q["kind"] == "Shared" else "Shared")
    if q["loan"] is None:
        x.reject([(b.raw["inferred"], str(q["region"]), "")], "inferred region")
    else:
        x.change(i, "region", 99999)
    if q["loan"] is not None:
        x.reject([(b.raw["loans"][q["loan"]], "store", q["place"])], "wrong loan")
    if reason != captured:
        x.reject([(x.d.hir, "use", [])], "missing target")
        x.reject([(x.d.tokens, m.handle, set())], "no target token")
    if q["fields"]:
        x.change(i, "fields", ["other"])
        x.reject([(x.d.hir, "field", [])], "no field HIR")
        x.reject([(x.d.members[m.binding], (0,), "other")], "different field")
    if reason != initial:
        x.change(n, "imaginary", True)
        x.change(n, "successor", [0, 0])
        x.reject([(b.raw, "region_exits", [r for r in b.raw["region_exits"]
                                           if r != [e["successor"], e["loan"]]])], "missing exit")
    if reason == captured:
        j = only(j for j in b.kind["Borrow"] if loan_key(b.events[j]) == loan_key(e))
        stage = issue_store(b, j)
        arg = sole(b, stage, READS)
        agg = only(j for j in b.peers(b.events[arg]["at"], "Assignment") if closure_at(b.events[j]))
        payload = b.d.bodies[closure_at(b.events[agg])]
        x.reject([(x.d.hir, "closure", [])], "no HIR closure")
        x.reject([(payload["vars"][1], "names", [])], "lost debug field")
        x.reject([(payload["vars"][1], "ty", "Other")], "wrong closure type")
        x.change(agg, "place", dict(local=0, projection=[]))
        x.change(arg, "ordinal", 999)
        x.change(stage, "op", "Use")
        x.change(j, "store", e["place"])
        x.change(j, "region", 99999)
        x.wording("ends", "continues", 0)
    return x


check("bkfix3_review", 24, 1, initial, "FnMut")
check("boxed_closure_borrow_1104", 10, 18, initial, "Fn call")
check("boxed_closure_drop_1107", 8, 20, initial, "immutable")
check("closure_mutex_795", 4, 1, initial, "*f")
check("closure_field_call", 11, 8, initial, "w.f")
check("closure_field_call", 11, 15, finish, "w.f")
field = "shapes/cxrt1_p07_generic_closure_field"
check(field, 6, 7, initial, "task.run").wording("requires mut", "forbids mut", 0)
check(field, 6, 34, finish, "task.run")
check("shapes/v13b_f17_fnmut_counter", 3, 24, initial, "each pass")
check("closure_capture_through_ref", 3, 14, captured, "*r")
check("known_bugs/1627_closure_unique_capture", 5, 13, captured, "unique")
check("rtfix1_rt03_closure_unique_immutable_capture", 3, 18, captured, "add_bang").wording("true", "false", 0)
check("combos/closure_created_inside_let_chain_borrows_first_binding", 3, 23, captured, "both tests")

# Two invocations on the same line and handle with the same unqualified words.
folder = base / sys.argv[1]
d = rb.Drawing(folder, folder / "combos/closure_captures_ref_to_extended_temporary.rs.z")
b = Body(d, d.bodies[3], list(pointer_targets(d)))
run(b)
assert all(not b.reasons[n] for n in (11, 17, 20, 27))
summary()
