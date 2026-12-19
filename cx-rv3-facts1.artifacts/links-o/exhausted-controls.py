"""Check all real predecessor moves, tag tests and the elaborated action set."""
import sys

from observe_case import Body, Trial, base, only, pointer_targets, rb, replace, summary
from rv3_link_o_exhausted import checked, run
from rv3_observe import WRITERS


def check(path, owner, i, reason, word):
    x = Trial(run, path, owner, i, expect="drop with no destructor after " + reason)
    b = x.b
    tags, steps, dep, cases = checked(b, i)
    e = b.events[i]
    p = e["place"]
    l = p["local"]
    target = x.claim[1][0][0]
    m = b.by_target[target].m
    x.detach(0)
    x.wording(word, "other", 0)
    for prop, change in (("role", "title"), ("endpoints", m.endpoints[::-1]), ("end", m.end + 1),
                         ("words", [s + " " + s for s in m.words])):
        x.reject([(x.d.marks, target, replace(m, **{prop: change}))], prop)
    x.reject([(x.d.hir, "definition", [])], "no binding")
    x.reject([(b.site(i), "span", [0, 1])], "not this close")
    x.reject([(b.v[l], "needs_drop", False)], "no glue")
    for flag in ("drop_live", "glue", "tracked", "replace"):
        x.change(i, flag, not e[flag])
    for name in ("glue_paths", "normal", "arrivals"):
        x.change(i, name, [])
    x.change(i, "drop_origins", [e["at"]])
    graph = b.raw["runtime_graph"]
    idx = next(j for j, bb in enumerate(graph) if not bb["cleanup"])
    x.reject([(graph, idx, dict(graph[idx], op="drop", at=e["at"]))], "retained normal Drop")
    x.reject([(b.raw, "runtime_graph", [])], "no runtime graph")
    for n in steps:
        q = b.events[n]
        if q["k"] == "Move" and q["place"]["local"] == l:
            x.change(n, "move_out", [])
            x.change(n, "copy_type", True)
            x.change(n, "repr", dict(q["repr"], glue=False))
            x.change(n, "place", dict(local=0, projection=[]))
            x.change(i, "absent", [r for r in e["absent"] if r != q["place"]])
        if q["k"] == "Assignment" and q["op"] == "Discriminant" and q["input"] == p:
            x.change(n, "input", dict(local=0, projection=[]))
            for t in q["variants"]:
                if t["name"] in tags:
                    x.reject([(t, "destructor", True)], "active destructor")
                    if t["parts"]:
                        x.reject([(t, "parts", [])], "missing payload")
                    else:
                        x.reject([(t, "empty", False)], "missing empty proof")
        if q.get("op") == "SwitchInt":
            x.change(n, "ordinal", 1)
    if dep:
        ret = only(b.peers(dep.write, WRITERS, dict(local=0, projection=[])))
        x.change(ret, "place", p)
        x.wording("L" + str(dep.line), "L99999", 0)
        if dep.residual:
            x.wording("? fails", "? succeeds", 0)
        elif len(cases) > 1:
            x.wording("is true", "is false", 0)
    return x


whole = "complete move cut"
check("branch_value_local_994", 4, 15, whole, "Nothing")
check("edition2024/dead_else_987", 6, 77, whole, "Nothing")
check("edition2024/if_let_chain_irrefutable_move", 3, 95, whole, "pair")
check("known_bugs/1711_struct_inner_move_chain", 10, 80, whole, "Nothing")
check("call_arg_branch_value_1174", 6, 142, "moved String", "String")
check("match_guard_reads_binding", 3, 123, "moved String", "String")
check("struct_literal_moves_1173", 12, 426, "variant moves", "Nothing")
check("combos/enum_guard_before_range_arm", 10, 70, "variant moves", "score")
check("combos/fsm_cond_init_from_enum_match", 11, 37, "empty variant on return", "Banned")
check("known_bugs/1594_let_else_one_line_binds_at_join", 8, 101, "empty variant on return", "None")
check("known_bugs/1585_unused_ref_binding_nested_return", 6, 24, "moved payload on return", "Some")
check("edition2024/if_let_chain_else_try_moved", 4, 158, "moved payload on ?", "Some")

# Indeterminate arm, a closing clause for a different tag and an
# overlapping plain close already covered by a separate proof.
folder = base / sys.argv[1]
for name, owner, ns in (("pattern_struct_fields_scope", 10, [297, 299]), ("exit_if_let_local_break", 3, [57]),
                        ("known_bugs/1585_unused_ref_binding_nested_return", 6, [21])):
    d = rb.Drawing(folder, folder / (name + ".rs.z"))
    b = Body(d, d.bodies[owner], list(pointer_targets(d)))
    run(b)
    assert all(not b.reasons[n] for n in ns)
summary()
