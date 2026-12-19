"""A copied subscript is an input. A copied element comes from the result."""
from observe_case import Trial, only, replace, summary
from rv3_arguments import sole
from rv3_calls import call
from rv3_link_index import subscript
from rv3_link_index_copies import index_copies
from rv3_transfers import using


def common(t, q):
    b = t.b
    c = call(b, q.result)
    for j, (k, *_) in enumerate(t.claim[1]):
        t.detach(j)
        m = t.d.marks[k]
        t.reject([(t.d.marks, k, replace(m, role="line"))], "role")
        if m.lane:
            t.reject([(t.d.marks, k, replace(m, lane=""))], "missing arm")
        if m.role == "arrow":
            for end in (0, 1):
                labels = list(m.symbols)
                labels[end] = "sibling"
                t.reject([(t.d.marks, k, replace(m, symbols=tuple(labels)))], "symbol")
                sides = list(m.endpoints)
                sides[end] = "9999"
                t.reject([(t.d.marks, k, replace(m, endpoints=tuple(sides)))], "endpoint")
    t.reject([(t.d.hir, "operation", [])], "no HIR subscript")
    t.reject([(t.d.hir, "use", [])], "no use")
    t.reject([(c.block, "arguments", c.block["arguments"][::-1])], "receiver and key reversed")
    t.reject([(c.block, "call_source", "Normal")], "written call")
    t.reject([(c.block, "method", False)], "method")
    t.change(q.result, "callee", "std::ops::Deref::deref")
    t.change(q.result, "type", "&u16")
    t.change(q.result, "arity", 1)
    t.change(q.result, "place", dict(local=0, projection=[]))
    t.change(q.moved, "ordinal", 2)
    t.change(q.moved, "move_out", [])
    t.change(q.moved, "copy_type", q.mutable)
    t.change(q.stage, "auto_ref", False)
    t.change(q.stage, "type", "&u16")
    t.change(q.loan, "store", dict(local=0, projection=[]))
    t.change(q.loan, "kind", "Shared" if q.mutable else "Mut { kind: Default }")


def key(f, owner, i, cue=None):
    t = Trial(index_copies, f, owner, i)
    b = t.b
    n = using(b, i)
    j = sole(b, i)
    q = subscript(b, call(b, j).result)
    assert t.claim[0] == (i, n)
    common(t, q)
    m = t.d.marks[t.claim[1][0][0]]
    h = m.endpoints[0]
    t.reject([(t.d.tokens, h, t.d.tokens[h] - {q.op[10:12]})], "missing key token")
    x = only(s.target for s in b.lines[m.line] if s.m.role == "fn" and s.m.symbols == m.symbols
             and s.m.endpoints == m.endpoints and s.m.lane == m.lane)
    glyph = t.d.marks[x]
    t.reject([(t.d.marks, x, replace(glyph, hit=None))], "missing index glyph")
    t.reject([(t.d.marks, x, replace(glyph, words=["other", glyph.words[1]]))], "different subscript")
    t.wording(q.text, "other[2]", 0)
    if cue:
        t.wording(cue, "other", 0)
    t.change(n, "copy_type", False)
    t.change(n, "type", "u32")
    t.change(n, "place", dict(local=0, projection=[]))
    t.change(i, "type", "u32")
    t.change(i, "op", "Cast")
    t.change(j, "move_out", [])
    t.change(j, "ordinal", 1)
    t.change(j, "type", "u32")
    t.change(j, "place", b.events[q.moved]["place"])


def value(f, owner, i, field=None, cue=None):
    t = Trial(index_copies, f, owner, i)
    b = t.b
    n = using(b, i)
    q = subscript(b, only(b.defs[b.events[n]["place"]["local"]]))
    assert t.claim[0][-3:] == (q.result, i, n)
    common(t, q)
    m = t.d.marks[t.claim[1][0][0]]
    ident = m.binding
    h = only(k for k, label in t.d.columns.items() if label == m.column.partition(".")[0]
             and b.binding(m, k) == ident)
    t.reject([(t.d.tokens, h, t.d.tokens[h] - {(ident.start, ident.stop)})], "unlinked receiver")
    t.change(n, "copy_type", False)
    t.change(n, "place", dict(b.events[n]["place"], projection=[]))
    t.change(n, "type", "u32")
    t.change(i, "type", "u32")
    t.change(i, "place", b.events[q.stage]["place"])
    if field:
        assert t.claim[0][:2] == (q.stage, q.moved)
        t.reject([(t.d.hir, "field", [])], "no field")
        t.reject([(t.d.hir, "initializer", [])], "different initializer")
        t.change(q.loan, "fields", ["sibling"])
        t.change(q.loan, "place", dict(b.events[q.loan]["place"], projection=[dict(field=999)]))
        t.wording(q.text, "other[1]", 0)
        for k in (1, 2):
            t.wording(field, "other", k)
    else:
        t.wording("return value", "caller slot", 1)
        t.wording(q.text, "other[1]", 1)
        if cue:
            t.wording(cue, "other", 1)
        else:
            t.wording(q.text, "other[1]", 0)


key("borrow_elem_vec_of_refs_894", 4, 21)
key("combos/labeled_loop_borrow_released_on_break_outer", 3, 39, "each pass")
key("combos/nll_conditional_return_of_borrow_works_via_re_index", 3, 48, "Some")
key("combos/two_phase_compound_assign_index_in_loop", 3, 59, "each pass")
key("fubatch1_loop_exit_lines", 3, 24)
key("fubatch1_loop_exit_lines", 3, 49, "each pass")
key("fubatch1_loop_exit_lines", 4, 24)
key("return_elem_reborrow", 6, 7)
key("rv3_1969_review", 6, 9)
key("shapes/v13_s36_loop_break_ref", 3, 35, "len()")
value("holder_borrows_1094", 10, 34, "shelf.items")
value("struct_field_holder_1088", 19, 117, "shelf.items")
value("struct_field_holder_1088", 19, 255, "other.items")
value("p4_indexed_review", 32, 73, "shelf.items")
value("known_bugs/1823_shared_ref_of_mut_siblings", 9, 9)
value("lender_via_trait_or_ref_1089", 8, 9)
value("return_element_copy", 11, 9)
value("lifetime_inside_arg_1084", 9, 27, cue="false")
summary()
