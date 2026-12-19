"""Output field, code token, argument and every intermediate slot matter."""
from observe_case import Trial, replace, summary
from rv3_calls import call
from rv3_link_field_glyphs import field_glyphs


def check(f, o, n, callid, reads, packed=True):
    a = Trial(field_glyphs, f, o, n)
    a.detach(0)
    k = a.claim[1][0][0]
    m = a.d.marks[k]
    assert m.role == "fn"
    a.reject([(a.d.marks, k, replace(m, role="arrow"))], "role")
    a.reject([(a.d.marks, k, replace(m, symbols=("wrong", m.symbols[1])))], "function symbol")
    a.reject([(a.d.tokens, m.handle, set())], "code token")
    for key in (["application", "argument", "initializer"] if packed else ["application", "argument"]):
        a.reject([(a.d.hir, key, [])], "missing " + key)
        a.reject([(a.d.hir, key, a.d.hir[key] * 2)], "ambiguous " + key)
    if packed:
        a.reject([(a.d.marks, k, replace(m, symbols=(m.symbols[0], "other")))], "field symbol")
    for j in reads:
        a.change(j, "ordinal", 39)
        a.change(j, "move_out", [])
        a.change(j, "type", "Other")
        a.change(j, "copy_type", True)
    a.change(callid, "callee", "other::call")
    a.change(callid, "successor", [0, 0])
    c = call(a.b, callid)
    a.reject([(c.block, "callee", "other::call")], "MIR target")
    a.reject([(c.block["arguments"][0], "span", [0, 1])], "actual slot")
    return a


pair = "rc_inside_drop_1629"
a = check(pair, 12, 0, 1, [2, 7])
a.wording("String::new", "String::from", 0)
a.wording("Rc::new", "Box::new", 0)
a.change(0, "callee", "other::new")
a.change(8, "ordinal", 0)
a.reject([(a.d.hir, "member_expr", [])], "member spans")
siblings = [a.d.marks[i] for i in (40, 41)]
assert siblings[0].words == siblings[1].words and siblings[0].endpoints != siblings[1].endpoints
a.reject([(a.d.marks, 40, replace(siblings[0], endpoints=siblings[1].endpoints))], "other field")
b = check(pair, 12, 3, 4, [5, 8])
b.change(3, "callee", "other::new")
c = check("box_contents_move_pattern", 4, 0, 1, [2, 4])
c.reject([(c.d.hir, "product_expr", [])], "tuple expression")
d = check("box_list_while_let_2018", 6, 0, 7, [3, 8, 10])
d.wording("field val", "field next")
d.change(0, "successor", [0, 0])
e = check("box_list_while_let_2018", 6, 2, 7, [8, 10])
e.wording("Node", "Other")
f = check("rv3_table_titles_1848", 13, 0, 7, [3, 8, 11])
f.wording("field x", "field y")
g = check("combos/or_pat_slice_pat_partial_array_move", 5, 2, 10, [3, 7, 11], False)
g.wording("element 1", "element 0")
g.wording("Some value", "None value")
g.wording("arr in", "xs in")
g.change(1, "callee", "Other::from")
h = check("combos/guard_on_or_pattern_runs_per_alt", 4, 1, 10, [2, 6], False)
h.wording("first field", "second field")
h.wording("pair in", "data in")
i = check("stored_borrow_derived_holder_1015", 19, 49, 48, [49, 54])
i.wording("copied", "cloned")
j = check("unbound_param_drop_1243", 9, 18, 26, [27], False)
j.wording("argument 1", "argument 2")
summary()
