"""Pin the length test, exact receiver and recipient in a slice pattern."""
import sys

from observe_case import Body, Trial, base, only, pointer_targets, rb, replace, summary
from rv3_borrows import issued, issue_store
from rv3_calls import call
from rv3_link_o_projections import measured
from rv3_link_o_slices import run
from rv3_results import vec_array


def check(path, owner, i, part, via, word):
    x = Trial(run, path, owner, i, expect="slice pattern borrows " + part + " via " + via)
    b = x.b
    q = b.events[i]
    local = q["place"]["local"]
    dst = q["store"]["local"]
    j = only(b.defs[local])
    steps = measured(b, i, 1)
    x.wording(word, "other", 0)
    for k, (target, *_) in enumerate(x.claim[1]):
        x.detach(k)
        m = x.d.marks[target]
        for attr, change in (("role", "title"), ("end", m.end + 1), ("endpoints", m.endpoints[::-1]),
                             ("words", [s + " " + s for s in m.words])):
            x.reject([(x.d.marks, target, replace(m, **{attr: change}))], attr)
        if via == "as_slice":
            x.wording("nonempty", "empty", k)
    x.reject([(x.d.hir, "definition", [])], "no HIR definition")
    x.reject([(x.d.hir, "binding", [])], "no binding")
    x.reject([(x.d.hir, "use", [])], "wrong receiver")
    x.reject([(b.site(i), "span", [0, 1])], "not this binding")
    x.reject([(b.v[dst]["pattern"], "span", [0, 1])], "lost pattern")
    x.reject([(b.raw["inferred"], str(q["region"]), "")], "missing region")
    x.change(i, "kind", "Mut { kind: Default }")
    x.change(i, "store", dict(local=0, projection=[]))
    x.change(i, "loan", 0)
    x.change(i, "fields", ["other"])
    if part == "first element":
        for key, val in (("offset", 1), ("min_length", 2), ("from_end", True)):
            index = dict(q["place"]["projection"][1]["constant_index"], **{key: val})
            x.change(i, "place", dict(local=local, projection=["deref", {"constant_index": index}]))
    else:
        for key, val in (("from", 0), ("to", 1), ("from_end", False)):
            sub = dict(q["place"]["projection"][1]["subslice"], **{key: val})
            x.change(i, "place", dict(local=local, projection=["deref", {"subslice": sub}]))
    x.change(issue_store(b, i), "op", "Use")
    x.change(issue_store(b, i), "type", "&Other")
    x.change(steps[0], "ordinal", 1)
    x.change(steps[1], "operator", "Lt")
    x.change(steps[3], "usize", 0)
    x.change(steps[-2], "operator", "Not")
    x.change(steps[-1], "place", dict(local=0, projection=[]))
    x.change(j, "place", dict(local=0, projection=[]))
    if via == "as_slice":
        c = call(b, j)
        target = x.claim[1][0][0]
        m = x.d.marks[target]
        x.reject([(x.d.marks, target, replace(m, symbols=("other", m.symbols[1])))], "wrong source")
        x.wording("as_slice", "as_str", 0)
        x.wording("immutable", "mutable", 1)
    else:
        r = issued(b, j)
        c = call(b, only(b.defs[b.events[r]["place"]["local"]]))
        x.change(r, "kind", "Mut { kind: Default }")
        x.change(j, "auto_ref", True)
        x.reject([(x.d.hir, "address", [])], "lost reborrow")
        index = c.args[2]
        x.change(index, "ordinal", 0)
        x.change(index, "type", "std::ops::RangeFrom")
        x.change(b.definition(index), "aggregate", None)
    x.change(c.result, "callee", "other")
    x.change(c.result, "arity", 0)
    x.change(c.args[1], "ordinal", 0)
    x.change(c.args[1], "copy_type", False)
    a = b.definition(c.args[1])
    origin = issued(b, a)
    x.change(a, "auto_ref", False)
    x.change(origin, "store", q["store"])
    src = b.events[origin]["place"]["local"]
    if b.events[origin]["fields"]:
        x.reject([(x.d.hir, "field", [])], "wrong field")
        x.change(origin, "fields", ["missing"])
    if not b.v[src]["arg"]:
        initial = only(b.defs[src])
        array = vec_array(b, call(b, initial))
        x.change(initial, "callee", "std::vec::Vec::<T>::new")
        x.change(array, "aggregate", dict(b.events[array]["aggregate"], arity=0))


check("rv3_call_result_projections", 9, 23, "first element", "as_slice", "element 0")
check("rv3_call_result_projections", 9, 36, "subslice", "as_slice", "index 1")
check("loan_returned_in_one_arm_1417", 11, 35, "subslice", "as_slice", "_rest")
check("rv3_issues/1606_two_bindings_one_arm_dot", 3, 24, "first element", "as_slice", "slice returned")
check("arm_local_lender_outer_holder_1498", 7, 66, "first element", "full range", "v[..][0]")
check("arm_local_lender_outer_holder_1498", 7, 69, "subslice", "full range", "v[..][1..]")
check("known_bugs/1566_arm_ref_copy_end", 6, 59, "first element", "full range", "x2")
check("edition2024/progen_1906_index_receivers", 5, 59, "first element", "full range", "p.items")

# Do not infer a nonempty input from the pattern. The guard can be
# inconsistent with an earlier method result, or have no usable heading.
folder = base / sys.argv[1]
for path, owner, ns in (("let_else_slice_1934", 3, [17]),
                        ("edition2024/rv3_1955_nested_let_else", 4, [17]),
                        ("arm_local_ref_caller_end_1502", 4, [60, 63])):
    d = rb.Drawing(folder, folder / (path + ".rs.z"))
    b = Body(d, d.bodies[owner], list(pointer_targets(d)))
    run(b)
    assert all(not b.reasons[n] for n in ns)
summary()
