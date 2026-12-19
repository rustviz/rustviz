"""Receipts identify the complete slot, even across lines or equal calls."""
from observe_case import Trial, replace, summary
from rv3_link_inner_values import inner_values


def remove(x, key):
    x.reject([(x.d.hir, key, [])], "missing " + key)
    x.reject([(x.d.hir, key, x.d.hir[key] * 2)], "duplicate " + key)


def check(f, body, n, first, reads, keys):
    x = Trial(inner_values, f, body, n)
    for j in range(len(x.claim[1])):
        x.detach(j)
        k = x.claim[1][j][0]
        m = x.d.marks[k]
        x.reject([(x.d.marks, k, replace(m, role="fn"))], "role")
        x.reject([(x.d.marks, k, replace(m, endpoints=("other", None)))], "endpoint")
    x.change(first, "type", "Other")
    x.change(first, "callee", "other::call")
    x.change(first, "successor", [0, 0])
    for i in reads:
        x.change(i, "ordinal", 31)
        x.change(i, "move_out", [])
        x.change(i, "copy_type", True)
        x.change(i, "type", "Other")
        x.change(i, "place", dict(x.b.events[i]["place"], projection=["deref"]))
    for key in ("application", *keys):
        remove(x, key)
    return x


slots = ("member_expr", "product_expr")
binding = ("initializer", "argument", *slots)
arr = "combos/enum_array_slice_pat_partial_consume"
a = check(arr, 11, 0, 0, [2, 14], binding)
assert [a.d.marks[k].line for k, *_ in a.claim[1]] == [14, 18]
a.wording("arr[0]", "arr[1]", 0)
a.wording("arr[0]", "arr[1]", 1)
a.wording("Word payload", "Other payload", 0)
a.wording("String::from", "String::new", 1)
b = check(arr, 11, 10, 9, [11, 17], binding)
b.wording("arr[3]", "arr[0]", 0)
b.wording("arr[3]", "arr[0]", 1)
c = check("array_of_strings_drop", 4, 55, 55, [59], ("operation", "use", *slots))
c.wording("again[0]", "again[1]")
c.change(58, "type", "Other")
d = check("slice_elem_moves_1285", 7, 1, 0, [2, 6], binding)
d.wording("Some payload", "None payload")
d.wording("opts[0]", "opts[1]")
d.change(5, "type", "[std::option::Option<std::string::String>; 3]")
e = check("or_pattern_arms", 3, 1, 0, [2, 5], ("initializer", "argument"))
e.wording("Ok payload", "Err payload")
e.wording("Some payload", "None payload")
f = check("or_pattern_if_let_struct_different_places", 5, 4, 0, [2, 5, 15], binding)
f.wording("t.0", "t.1")
f.wording("field n", "field q")
f.wording("Some payload", "None payload")
q = f.b.events[1]["aggregate"]
f.change(1, "aggregate", dict(q, fields=["other"]))
g = check("or_pattern_let_reassign_holds", 6, 64, 59, [61, 65], ("operation", "use", "argument"))
assert g.claim[0] == (60, 65, 64)
g.wording("String in p.a", "String in p.b")
g.wording("holds an Option", "holds a Result")
g.change(64, "unsize_slice", True)
g.change(60, "aggregate", dict(g.b.events[60]["aggregate"], variant=0))
h = check("rtfix1_rt16_method_option_mut_chain", 7, 1, 1, [3, 6], binding)
h.wording("L14", "L12")
h.wording("holder.item", "holder.other")
i = check("pattern_struct_fields_scope", 10, 1, 1, [3], binding)
i.wording("field name", "field n")
summary()
