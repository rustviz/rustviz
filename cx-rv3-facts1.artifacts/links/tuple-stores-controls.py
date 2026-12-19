"""Recheck every portion of a temporary, including the last field."""
from observe_case import Trial, only, replace, summary
from rv3_link_tuple_stores import complete, tuple_stores


def check(f, o, n):
    t = Trial(tuple_stores, f, o, n)
    b = t.b
    q = complete(b, n)
    seen = set()
    for x, (target, *bounds) in enumerate(t.claim[1]):
        m = b.d.marks[target]
        if target not in seen:
            seen.add(target)
            t.detach(x)
            for key, val in (("role", "title"), ("symbols", ("other", "")), ("end", m.end + 1)):
                t.reject([(b.d.marks, target, replace(m, **{key: val}))], key)
        for style, (start, size) in enumerate(bounds):
            for pos in range(start, start + size):
                cue, text = b.by_target[target].words[style][pos]
                words = list(m.words)
                words[style] = words[style].replace(cue + text, "Other event.")
                t.reject([(b.d.marks, target, replace(m, words=words))], "sentence " + str(style))
    t.reject([(b.d.hir, "product_expr", [])], "tuple")
    t.reject([(b.d.hir, "member_expr", [])], "members")
    t.reject([(b.site(n), "callsite", [0, 2])], "callsite")
    t.reject([(b.v[q.local], "product_fields", 1)], "arity")
    t.reject([(b.v[q.local], "needs_drop", False)], "drop glue")
    t.change(n, "type", "(Other, Other)")
    t.change(n, "aggregate", dict(q.shape, constants=[1]))
    t.change(n, "aggregate", dict(q.shape, kind="array"))
    t.change(n, "place", dict(local=q.local, projection=[dict(field=1)]))
    for pos, j in q.operands.items():
        t.change(j, "ordinal", (pos + 1) % len(q.operands))
        t.change(j, "copy_type", True)
        t.change(j, "type", "Other")
        t.change(j, "move_out", [])
        d = b.definition(j)
        t.reject([(b.site(d), "span", q.members[(pos + 1) % len(q.operands)])], "operand")
        t.change(d, "type", "Other")
        if b.events[d]["k"] == "CallResult":
            t.change(d, "callee", "other")
            t.change(d, "successor", [0, 0])
        else:
            i = only(b.peers(b.events[d]["at"], "Move"))
            t.change(i, "move_out", [])
            t.change(i, "copy_type", True)
    if "destructuring" in t.claim[2]:
        t.reject([(b.d.hir, "operation", [])], "last store")
        t.reject([(b.d.hir, "definition", [])], "hidden definition")
        t.reject([(b.d.hir, "initializer", [])], "shared initializer")
        for i in b.users[q.local]:
            if b.events[i]["k"] == "Move":
                t.change(i, "place", dict(local=q.local, projection=[dict(field=5)]))
                t.change(i, "fields", ["other"])
    else:
        t.reject([(b.d.hir, "use", [])], "resolved input")
        t.reject([(b.v[q.local]["source"], "span", [1, 2])], "different temporary")
        for pos in range(len(q.operands)):
            m = b.by_target[t.claim[1][2 * pos][0]].m
            key = m.endpoints[1]
            t.reject([(b.d.columns, key, "(other)")], "other destination")
    return t


check("match_tuple_literal_moves", 3, 12).wording("first field", "second field", 0)
check("tuple_scrutinee_ref", 3, 87)
check("tuple_scrutinee_ref_1363", 6, 13)
check("edition2024/tuple_let_chain_971", 7, 6)
check("or_pattern_tuple_scrutinee", 4, 12).wording("third field", "second field", 4)
check("shapes/v13b_f07min_m4", 3, 6)
check("destructure_cycle_1343", 5, 8)
check("destructure_cycle_1343", 5, 46).wording("moved from b", "moved from c", 2)
check("destructure_assign_parts", 8, 91)
check("edition2024/assignment_replacements_p4", 13, 24)
check("combos/arm_move_then_destr_assign_restores_both", 3, 15)
check("combos/destr_assign_into_moved_struct_fields", 6, 5)
check("combos/destr_assign_swap_no_drop_vs_overwrite_drops", 8, 6)
check("combos/generic_mem_swap_vs_destr_assign_swap", 4, 6)
summary()
