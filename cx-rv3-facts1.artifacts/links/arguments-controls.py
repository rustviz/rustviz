"""An identical function name cannot stand for the other input or the other result."""
from dataclasses import replace
from observe_case import Trial, summary
from rv3_link_arguments import argument, arguments


def trial(name, owner, n):
    x = Trial(arguments, "combos/" + name, owner, n)
    b = x.b
    ids, refs, _ = x.claim
    i, j = ids[:2]
    c = argument(b, i, j)
    outer = c.result
    x.detach(0)
    k = refs[0][0]
    m = x.d.marks[k]
    end = m.endpoints[1]
    assert all(w[0] == k for w in refs) and b.d.temp_bindings[end].local == b.events[outer]["place"]["local"]
    x.reject([(x.d.marks, k, replace(m, symbols=("other", m.symbols[1])))], "wrong callee on glyph")
    x.reject([(x.d.marks, k, replace(m, symbols=(m.symbols[0], "other")))], "wrong temporary on glyph")
    x.reject([(x.d.tokens, m.handle, set())], "glyph off token")
    x.reject([(x.d.hir, "argument", [])], "no HIR argument")
    x.reject([(x.d.hir, "application", [])], "no HIR application")
    x.reject([(c.block["arguments"][b.events[j]["ordinal"] - 1], "span", [0, 1])], "MIR argument span")
    x.change(outer, "callee", "other")
    x.change(outer, "arity", 10)
    x.change(outer, "place", dict(local=0, projection=[]))
    for event in ids:
        e = b.events[event]
        x.change(event, "place", dict(local=0, projection=[]))
        x.change(event, "type", "bool")
        if e["k"] == "Move":
            x.change(event, "move_out", [])
            x.change(event, "ordinal", 8)
            x.change(event, "op", "Use")
        elif e["k"] == "CallResult":
            x.change(event, "callee", "other")
            x.change(event, "successor", [0, 0])
        else:
            x.change(event, "op", "Use")
            agg = e["aggregate"]
            x.reject([(agg, "arity", agg["arity"] + 1)], "wrong arity")
    return x


a = trial("custom_drop_forbids_destr_assign_struct_unpack", 10, 0)
assert a.claim[0] == (2, 8, 0, 3, 1, 4)
a.wording("field a", "field b")
a.wording("field b", "field c")
a.wording("p in drain", "p in other")
a.wording("String::from", "String::new")
a.reject([(a.d.hir, "member_expr", [])], "no HIR fields")
# Same maker and same type, but the operand span belongs to the other field.
a.reject([(a.b.events[3]["place"], "local", 4), (a.b.events[4]["place"], "local", 3)], "exchanged sources")
a.reject([(a.b.events[2]["aggregate"], "fields", ["b", "a"])], "exchanged field names")
a.reject([(a.b.blocks[1], "targets", [*a.b.blocks[1]["targets"], [0, 0]])], "different normal edge")

a = trial("generic_array_slice_pat_copy_vs_move", 10, 7)
a.wording("element 1", "element 0")
a.wording("element 2", "element 1")
a.reject([(a.d.hir, "product_expr", [])], "missing array")
a = trial("disjoint_tuple_fields_borrow_and_move_separately", 4, 8)
a.wording("second field", "first field")
a = trial("nested_match_inside_guard_expr", 4, 1)
a.wording("Some value", "Ok value")
a.wording("first field", "second field")
a = trial("enum_nested_match_or_pat_move", 18, 4)
a.wording("Wrap value", "Next value")
a.wording("second field", "first field")
a.reject([(a.b.events[1]["aggregate"], "constants", [])], "missing companion constant")

a = trial("let_chain_cond_init_both_branches", 4, 2)
a.wording("new String", "new Vec")
a.wording("Some", "None")
a.wording("passed to choose", "passed to f")
a.reject([(a.b.events[1]["aggregate"], "name", "Other")], "different constructor")
a = trial("let_chain_cond_init_both_branches", 4, 7)
a.wording("argument 2", "argument 1")
a.wording("None", "Some")
a.reject([(a.b.events[4]["aggregate"], "name", "Some")], "different tag")
a = trial("let_else_shadows_outer_binding_safely", 4, 0)
a.wording("receives None", "receives Some")
summary()
