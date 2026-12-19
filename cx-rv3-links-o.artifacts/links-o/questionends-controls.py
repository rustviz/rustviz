"""Break, its typed residual transfer and the exact StorageDead or Drop."""
import sys

from observe_case import Body, Trial, base, only, pointer_targets, rb, replace, summary
from rv3_link_o_questionends import branch, run


def check(program, owner, n, expected):
    x = Trial(run, program, owner, n, expect=expected)
    b = x.b
    e = b.events[n]
    c, case, via = branch(b, n)
    source, put, read, result = via[-4:]
    p = e["place"]
    l = p["local"]
    indices, ((target, a, z),), _ = x.claim
    runs = list(indices[1:])
    end = only(b.peers(e["normal"], "ScopeEnd", p)) if runs else n
    assert indices[0] == n and len(runs) == int(expected == destroy)
    assert a[1] == z[1] == 1 + len(runs)
    m = b.by_target[target].m
    x.detach(0)
    x.wording("?", "!", 0)
    x.wording("scope", "loop", 0)
    if expected == before:
        x.wording("without", "after", 0)
        x.reject([(x.d.decls, m.binding, (0, 1, 0, 0))], "not in initializer")
    elif "fails" in m.words[0]:
        x.wording("fails", "succeeds", 0)
    else:
        x.wording("early exit", "later path", 0)
    for attr, val in (("role", "line"), ("end", 300), ("endpoints", m.endpoints[::-1])):
        x.reject([(x.d.marks, target, replace(m, **{attr: val}))], attr)
    if m.lane:
        x.reject([(x.d.marks, target, replace(m, lane=m.lane[:-1] + "1"))], "success lane")
        x.reject([(x.d.marks, target, replace(m, lane=""))], "absent lane")
        if "/" in m.lane:
            x.wording("matching Some", "matching None", 0)
            x.reject([(x.d.legs, (b.owner, m.lane.split("/")[0]), None)], "parent condition")
    x.reject([(x.d.tokens, m.handle, set())], "definition token")
    x.reject([(x.d.declared, m.handle, [])], "axis declaration")
    for kind in ("binding", "definition", "question", "lowered"):
        x.reject([(x.d.hir, kind, [])], kind)
    x.reject([(x.d.hir, "question", x.d.hir["question"] * 2)], "ambiguous question")
    x.reject([(x.d.by_definition, (b.body, m.binding.start, m.binding.stop), None)], "provenance")
    x.reject([(b.v[l], "guard_ref", True)], "guard view")
    x.reject([(b.blocks[e["at"][0]], "real", False)], "unreachable exit")
    x.reject([(b.site(n), "macros", ["m!"])], "expanded close")
    x.reject([(b.site(n), "callsite", [0, 1])], "other closing span")
    x.reject([(c.block, "lang", "Other")], "TryBranch")
    x.reject([(c.block, "callee", "unrelated")], "branch callee")
    x.reject([(c.site, "lowering", [])], "question lowering")
    x.change(case[4], "op", "Use")
    x.change(case[4], "input", dict(local=0, projection=[]))
    x.change(c.result, "type", "()")
    x.change(c.args[1], "move_out", [])
    x.change(source, "place", dict(local=0, projection=[]))
    x.change(put, "type", "()")
    x.change(read, "move_out", [])
    x.change(result, "type", "()")
    leave = b.blocks[b.events[result]["at"][0]]
    x.reject([(leave, "callee", "different")], "residual callee")
    x.reject([(leave, "lang", "Other")], "residual lang item")
    if leave["lang"] == "ResidualIntoTryType":
        x.reject([(x.d.hir, "jump", [])], "break from try block")
    else:
        x.change(result, "place", dict(local=l, projection=[]))
    if end is not None:
        x.reject([(b.site(end), "ends_slot", 0)], "different storage")
    else:
        x.reject([(x.d.hir, "block", [])], "parameter enclosure")
        x.reject([(b.v[l], "arg", False)], "not a parameter")
    if not runs:
        return
    x.wording("dropped", "kept", 0)
    for attr, val in (("tracked", False), ("drop_live", False), ("glue", False),
                      ("replace", True), ("normal", None), ("initialized", [])):
        x.change(n, attr, val)
    r = b.events[runs[0]]
    data = only(u for u in b.raw["runtime"] if u["runtime"] == r["runtime"])
    graph = only(v for v in b.raw["runtime_graph"] if v["bb"] == r["runtime"][0])
    for attr, val in (("op", "goto"), ("cleanup", True), ("at", [-1, 0])):
        x.reject([(graph, attr, val)], "runtime block " + attr)
    for attr, val in (("type", "u8"), ("fields", ["other"]), ("glue", False),
                      ("guard", {"flag": 0}), ("variant_gate", {"case": 0}),
                      ("place", dict(local=0, projection=[]))):
        x.reject([(data, attr, val)], "runtime " + attr)


before = "question failure before initialization"
storage = "storage ends on question failure"
destroy = "retained destruction on question failure"
check("try_block_drops_1656", 4, 33, destroy)
check("try_block_drops_1656", 5, 62, storage)
check("try_block_drops_1656", 6, 68, destroy)
check("rv3_issues/1726_try_block_scope_end", 3, 30, storage)
check("shapes/cr_p17_try_closure", 4, 46, destroy)
check("shapes/v13_s43_closure_q_returns_local", 4, 39, destroy)
check("combos/closure_returning_option_uses_try_op_independently", 4, 70, storage)
check("edition2024/if_let_chain_else_try", 4, 60, destroy)
check("edition2024/if_let_chain_else_try_moved", 4, 157, storage)
check("loop_exit_texts_1043", 14, 25, before)
check("shapes/cr_p17_try_closure", 4, 45, before)
check("vfix1_closure_question_owned", 4, 73, before)

folder = base / sys.argv[1]
for program, owner, n in (("try_block_drops_1656", 4, 38), ("try_block_drops_1656", 4, 37),
                          ("shapes/cr_p17_try_closure", 4, 52), ("staged_residual_drop_1911", 14, 55)):
    drawing = rb.Drawing(folder, folder / (program + ".rs.z"))
    b = Body(drawing, drawing.bodies[owner], list(pointer_targets(drawing)))
    run(b)
    assert not b.reasons[n]
summary()
