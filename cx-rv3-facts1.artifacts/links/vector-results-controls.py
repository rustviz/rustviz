"""Resolve a vec! builder and its actual element sources before reading the output."""
from observe_case import Trial, only, replace, summary
from rv3_arguments import sole
from rv3_calls import call
from rv3_link_vector_results import vector_results
from rv3_vectors import elements


def common(t, j):
    b = t.b
    c = call(b, j)
    items = list(elements(b, c))
    stage = items[0][0]
    writer = b.events[stage]
    shape = writer["aggregate"]
    handoff = c.args[1]
    box = writer["place"]["local"]
    allocation = only(k for k in b.defs[box] if not b.events[k]["place"]["projection"])
    for r, (k, *_) in enumerate(t.claim[1]):
        t.detach(r)
        m = t.d.marks[k]
        t.reject([(t.d.marks, k, replace(m, role="line"))], "role")
        if m.lane:
            t.reject([(t.d.marks, k, replace(m, lane=""))], "missing path")
        if m.role in ("fn", "arrow"):
            t.reject([(t.d.marks, k, replace(m, symbols=("other", "")))], "symbol")
            t.reject([(t.d.marks, k, replace(m, endpoints=(None, "99999")))], "endpoint")
            if m.handle:
                t.reject([(t.d.tokens, m.handle, set())], "macro token")
        else:
            key = m.binding
            root = only(h for h, v in t.d.columns.items() if v == m.column.partition(".")[0]
                        and b.binding(m, h) == key)
            t.reject([(t.d.tokens, root, set())], "binding token")
    t.reject([(t.d.hir, "product_expr", [])], "no array")
    t.reject([(t.d.hir, "member_expr", [])], "no elements")
    t.reject([(shape, "arity", shape["arity"] + 1)], "array size")
    t.reject([(shape, "kind", "tuple")], "aggregate")
    t.change(allocation, "callee", "other::new_uninit")
    t.change(stage, "place", dict(local=box, projection=["deref"]))
    t.change(stage, "type", "[bool; 1]")
    t.change(handoff, "ordinal", 2)
    t.change(handoff, "move_out", [])
    t.change(j, "callee", "std::vec::from_elem")
    t.change(j, "type", "std::vec::Vec<u16>")


def item(f, owner, n, producer, slot, *terms):
    t = Trial(vector_results, f, owner, n)
    b = t.b
    a, moved = t.claim[0]
    assert moved == n and b.definition(n) == a
    j = only(k for k in b.kind["CallResult"] if b.events[k]["callee"] == "std::boxed::box_assume_init_into_vec_unsafe"
             and any(part[2] == n for part in elements(b, call(b, k))))
    common(t, j)
    pos = b.events[n]["ordinal"]
    t.wording(producer, "unknown", len(t.claim[1]) - 1)
    t.wording(slot, "another", len(t.claim[1]) - 1)
    for term in terms:
        t.wording(term, "other", 0)
    t.change(n, "ordinal", 1 if pos == 0 else 0)
    t.change(n, "move_out", [])
    t.change(n, "copy_type", True)
    t.change(n, "type", "u32")
    t.change(n, "place", dict(local=0, projection=[]))
    t.change(a, "type", "u32")
    t.change(a, "callee", "other::from")
    if producer == "format!":
        m = call(b, a).args[1]
        t.change(m, "move_out", [])
        t.change(b.definition(m), "callee", "other::format")
    else:
        t.reject([(t.d.hir, "application", [])], "inner call")
    if b.events[j]["place"]["local"] != 0:
        if len(t.claim[1]) == 2:
            t.reject([(t.d.hir, "initializer", [])], "outer initializer")
        r = sole(b, j, {"Move"})
        if r is not None:
            t.change(r, "move_out", [])
            if b.events[r]["op"] == "Aggregate":
                t.change(r, "ordinal", b.events[r]["ordinal"] + 1)
    elif t.d.marks[t.claim[1][0][0]].role == "arrow":
        glyph = only(x.target for x in b.lines[t.d.marks[t.claim[1][0][0]].line]
                     if x.m.role == "fn" and x.m.symbols == ("vec!", ""))
        t.reject([(t.d.marks, glyph, replace(t.d.marks[glyph], hit=None))], "missing macro glyph")


def result(f, owner, j, term):
    t = Trial(vector_results, f, owner, j)
    common(t, j)
    t.wording(term, "other", 0)
    if len(t.claim[0]) == 1:
        t.change(j, "place", dict(local=1, projection=[]))
    else:
        _, n, i = t.claim[0]
        t.change(n, "move_out", [])
        t.change(n, "copy_type", True)
        t.change(n, "place", dict(local=0, projection=[]))
        t.change(i, "type", "u16")
        t.change(i, "place", dict(local=0, projection=[]))
        t.reject([(t.d.hir, "use", [])], "assignment use")
        t.wording("vec!", "other", 1)


two = "temporary_drop_if_while_for"
mixed = "known_bugs/1682_mixed_vec_elements"
made = "known_bugs/1682_vec_macro_element_move"
result(two, 4, 11, "vec!")
item(two, 4, 4, "String::from", "0 of the return value", "vec!")
item(two, 4, 5, "String::from", "1 of the return value", "vec!")
result("nfix1_opened_drop", 15, 18, "Vec")
result("vec_macro_moves", 4, 10, "Vec")
result(mixed, 7, 22, "flag")
item(mixed, 7, 16, "format!", "1 of the return value", "flag")
item(mixed, 7, 33, "format!", "0 of the return value", "else")
result(mixed, 5, 18, "moved")
item(mixed, 5, 11, "format!", "dst[0]", "moved")
result(made, 4, 56, "moved")
item(made, 4, 49, "format!", "v[0]", "moved")
item(made, 13, 12, "format!", "lv[1]", "vec!")
item("get_mut_write_861", 6, 286, "String::from", "b.items[0]", "moved")
item("for_head_moved_1129_1164", 15, 132, "String::from", "pair.0[0]", "moved")
item("shared_iter_loop_1081", 10, 7, "String::new", "inv.items[0]", "moved")
result("holder_borrows_1094", 6, 35, "moved")
summary()
