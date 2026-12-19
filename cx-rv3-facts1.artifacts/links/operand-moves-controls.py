"""Each source loss belongs to a single MIR slot and written operand."""
from observe_case import Trial, replace, summary
from rv3_link_operand_moves import consumer, operand_moves
from rv3_arguments import sole
from rv3_transfers import using
from rv3_receipts import inputs


def check(f, o, event):
    t = Trial(operand_moves, f, o, event)
    b = t.b
    for ix, (target, *bounds) in enumerate(t.claim[1]):
        t.detach(ix)
        m = b.by_target[target].m
        for key, val in (("end", m.line + 1), ("role", "title"),
                         ("symbols", ("other", "")), ("endpoints", (None, None))):
            t.reject([(b.d.marks, target, replace(m, **{key: val}))], key)
        for style, (start, width) in enumerate(bounds):
            for j in range(start, start + width):
                cue, text = b.by_target[target].words[style][j]
                words = list(m.words)
                words[style] = words[style].replace(cue + text, "Other event.")
                t.reject([(b.d.marks, target, replace(m, words=words))], "sentence " + str(style))
        if m.role == "dot":
            t.reject([(b.d.tokens, m.handle, set())], "source tokens")
        else:
            t.reject([(b.d.marks, target, replace(m, symbols=(m.symbols[0], "other")))], "return")
    for key in ("definition", "use", "editable"):
        t.reject([(b.d.hir, key, [])], key)
    if len(t.claim[0]) == 1:
        stages = [b.definition(j) for j in inputs(b, event).values()]
    else:
        stages = [t.claim[0][1]]
    for i in stages:
        n, j = using(b, i), sole(b, i)
        l = b.events[n]["place"]["local"]
        k = b.events[i]["place"]["local"]
        a, kind = consumer(b, i, j)
        t.reject([(b.v[k]["source"], "span", [8, 9])], "slot span")
        t.reject([(b.site(n), "callsite", [8, 9])], "callsite")
        for v in (b.v[k], b.v[l]):
            t.reject([(v, "ty", "i32")], "type")
            t.reject([(v, "copy_type", True)], "Copy")
            t.reject([(v, "needs_drop", not v["needs_drop"])], "glue")
        for u in (n, j):
            t.change(u, "move_out", [])
            t.change(u, "copy_type", True)
            t.change(u, "type", "i32")
        t.change(i, "unsize_slice", True)
        t.change(i, "op", "Cast")
        t.change(j, "ordinal", 3)
        if kind == "member":
            for key in ("product_expr", "member_expr"):
                t.reject([(b.d.hir, key, [])], key)
            t.change(a, "aggregate", dict(b.events[a]["aggregate"], arity=1))
            t.change(a, "type", "i32")
        else:
            t.reject([(b.d.hir, "operation", [])], "written assignment")
    return t


pair = "shapes/cr_p07_generic"
check(pair, 3, 7).wording("first field", "second field", 1)
check(pair, 3, 10).wording("second field", "first field", 1)
check(pair, 3, 11)
check("combos/generic_mem_swap_vs_destr_assign_swap", 4, 41)
check("combos/nested_box_never_copy_even_for_copy_inner", 3, 9)
check("index_assign_through_ref", 4, 2)
check("known_bugs/1686_pattern_else_lender", 3, 58)
check("assign_unmodelled_place", 8, 43)
check("combos/partial_move_and_reinit_through_nested_box", 6, 5)
check("or_pattern_tuple_scrutinee_nested", 3, 10)
check("tuple_scrutinee_part_columns", 7, 11)
summary()
