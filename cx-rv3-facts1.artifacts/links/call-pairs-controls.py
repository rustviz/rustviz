"""Distinct applications, order, handoff, parameter, path and result arrow."""
from observe_case import Trial, only, replace, summary
from rv3_calls import call
from rv3_link_call_pairs import call_pairs
from rv3_results import parameter


def check(file, body, inner, arg, outer, *, local=False):
    x = Trial(call_pairs, file, body, arg)
    assert x.claim[0] == tuple(j for j in (inner, arg, outer) if not x.b.rows[j]["rule"])
    x.detach(0)
    target = x.claim[1][0][0]
    m = x.d.marks[target]
    for item, label in (
            (replace(m, role="fn"), "glyph"),
            (replace(m, symbols=("other", m.symbols[1])), "source symbol"),
            (replace(m, symbols=(m.symbols[0], "other")), "target symbol"),
            (replace(m, endpoints=("other", m.endpoints[1])), "source handle")):
        x.reject([(x.d.marks, target, item)], label)
    for n in (inner, outer):
        x.change(n, "successor", [0, 0])
        x.change(n, "callee", "other::call")
        x.change(n, "arity", 81)
        x.change(n, "type", "Other")
        x.change(n, "place", dict(x.b.events[n]["place"], projection=["deref"]))
        callsite = call(x.b, n)
        x.reject([(callsite.block, "callee", "other::call")], "target")
        apps = x.d.hir["application"]
        x.reject([(x.d.hir, "application", [a for a in apps if a != callsite.written])], "no call")
        x.reject([(x.d.hir, "application", [*apps, callsite.written])], "duplicate call")
    for key in ("argument", "initializer"):
        x.reject([(x.d.hir, key, [])], "no " + key)
        x.reject([(x.d.hir, key, x.d.hir[key] * 2)], "duplicate " + key)
    x.change(arg, "ordinal", 0)
    x.change(arg, "move_out", [])
    x.change(arg, "type", "Other")
    x.change(arg, "copy_type", not x.b.events[arg]["copy_type"])
    e = x.b.events[arg]
    callsite = call(x.b, outer)
    slot = callsite.block["arguments"][e["ordinal"] - 1]
    x.reject([(slot, "span", [0, 1])], "actual argument")
    x.reject([(slot, "callsite", [0, 1])], "actual callsite")
    if callsite.written[-1] == "method":
        x.reject([(callsite.block, "method", False)], "method syntax")
    if local:
        name = parameter(callsite, e["ordinal"])
        assert name
        raw = only(body for body in x.d.bodies.values() if body["name"] == callsite.block["callee"])
        formal = raw["vars"][e["ordinal"]]
        x.reject([(formal, "names", [])], "missing formal")
        x.reject([(formal, "arg", False)], "not a parameter")
    return x


a = check("anonymous_fnparam", 3, 0, 2, 1, local=True)
a.wording("five", "six")
a.wording("z in inc", "x in inc")
b = check("approx_async_135", 7, 6, 8, 7, local=True)
b.wording("String::from", "String::new")
b.wording("t in plain", "x in plain")
c = check("combos/nested_box_never_copy_even_for_copy_inner", 5, 0, 2, 1)
c.wording("another Box::new result", "another Vec::new result")
c.wording("another ", "")
d = check("shapes/v13_s23_option_take_replace", 4, 17, 22, 20)
d.wording("argument 2", "argument 1")
e = check("shapes/v13_s24_builder_by_value", 9, 6, 11, 10, local=True)
e.wording("self in body", "x in body")
f = check("known_bugs/1581_nested_shared_ends", 4, 16, 20, 18)
f.wording("k == 0", "k == 1")
f.wording("matching None", "matching Some")
g = check("same_line_borrows_1529", 8, 39, 44, 43)
g.wording("Some arm", "None arm")
g.wording("In the Some arm, ", "")
g.reject([(g.d.hir, "leg", [])], "missing leg")
h = check("known_bugs/1686_pattern_else_lender", 3, 42, 46, 45)
h.wording("last", "first")
h.wording("Some arm", "None arm")
i = check("call_arg_branch_value_1174", 6, 62, 65, 63, local=True)
i.wording("d in wrap", "w in wrap")
summary()
