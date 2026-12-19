"""Distinguish two covered storage ends from a missing or rival exit."""
import sys

from observe_case import Body, Trial, base, only, pointer_targets, rb, replace, summary
from rv3_link_branch_ends import decision
from rv3_link_exits import arrival
from rv3_link_o_sharedclose import run
from rv3_paths import outcomes
from rv3_scopes import scope, scopes
from rv3_departures import routes


def lexical(b, n):
    # Feed the other end through its existing lexical reader. If
    # mutations make that sibling unreachable, the surviving end can
    # itself be a singleton. The proof under test needs both ends.
    p = b.events[n]["place"]
    j = only(h for h in b.kind["ScopeEnd"] if h != n and b.events[h]["place"] == p)
    if j is not None:
        exits = routes(b.d, b.raw).origins(b.events[j]["at"])
        if len(exits) == 1:
            leave, = exits
            hit = scope(b, j, leave, [n, j])
            if hit:
                b.record([j], [hit], "lexical end on each arrival",
                         rows={leave.line: "return ending storage"} if leave else {})
    run(b)


def check(program, owner, n, expected, token):
    x = Trial(lambda b: lexical(b, n), program, owner, n, expect=expected)
    b = x.b
    l = b.events[n]["place"]["local"]
    w = only(b.defs[l])
    j = only(h for h in b.kind["ScopeEnd"] if h != n and b.events[h]["place"]["local"] == l)
    _, refs, _ = x.claim
    assert len(refs) == (1 if expected == shared else 2)
    target = refs[0][0]
    m = b.by_target[target].m
    key = m.binding
    x.detach(0)
    x.wording("scope", "loop", 0)
    x.wording(token, "other", 0)
    x.reject([(x.d.tokens, m.handle, set(x.d.tokens[m.handle]) - {(key.start, key.stop)})], "declaration token")
    x.reject([(x.d.declared, m.handle, [])], "declaration")
    for tag in ("definition", "binding", "block", "let" if expected == early else "test"):
        x.reject([(x.d.hir, tag, [])], tag)
    for prop, val in (("role", "call"), ("end", m.end + 1), ("endpoints", m.endpoints[::-1]),
                      ("words", [s + " " + s for s in m.words])):
        x.reject([(x.d.marks, target, replace(m, **{prop: val}))], prop)
    for style in (0, 1):
        words = list(m.words)
        words[style] = "On this path, " + words[style]
        x.reject([(x.d.marks, target, replace(m, words=words))], "ambiguous path " + str(style))
    x.reject([(b.v[l], "user", False)], "hidden")
    x.reject([(b.v[l]["pattern"], "span", [0, 1])], "other pattern")
    x.change(w, "place", dict(local=0, projection=[]))
    x.change(w, "type", "Other")
    for z in (j, n):
        x.reject([(b.site(z), "ends_slot", 0)], "wrong storage")
        x.reject([(b.site(z), "span", [0, 1])], "wrong close")
        x.reject([(b.blocks[b.events[z]["at"][0]], "real", False)], "unreachable")
    start = b.events[w]["at"][0]
    x.reject([(b.blocks[start], "targets", [])], "early stop")
    x.reject([(b.blocks[start], "targets", [[start, 0]])], "cycle before end")
    cases = {c for z in (n, j) for c in outcomes(b, b.events[z]["at"][0])}
    for case in sorted(cases, key=str):
        read, made = decision(b, *case[2:4])[1]
        x.change(read, "ordinal", 1)
        x.change(read, "copy_type", False)
        x.change(made, "type", "Other")
    if expected == early:
        _, _, writer, _ = arrival(b, j)
        x.change(writer, "place", dict(local=l, projection=[]))
        x.wording("return at L", "return at L9", 1)
    return x


shared = "one lexical close after a let chain"
failed = "ordinary close paired with a failed condition"
early = "ordinary close paired with a line-specific return"
check("edition2024/chain_assign_then_move_603", 4, 35, shared, "a ")
check("edition2024/chain_multiline_split_1291", 7, 85, shared, "x ")
check("edition2024/value_not_resource_chain_1163", 4, 67, shared, "x ")
check("rv3_issues/1686_e_nested_let_chains_body", 3, 116, shared, "x2 ")
check("edition2024/rv3_1935_11", 3, 38, failed, "false")
check("geometry_1907/rv3_1907_2711_23_arrow_along_leg", 5, 58, failed, "matching Some")
check("branch_destructure_lenders_1405", 6, 443, early, "matches None")
check("branch_destructure_lenders_1405", 6, 456, early, "matches None")
check("edition2024/progen_1968_6607_conditional_shared_end_before_move", 4, 147, early, "x.len()")
check("edition2024/rv3_1955_09", 7, 100, early, "matches None")

folder = base / sys.argv[1]
for p, k, n in (("ctor_payload_copy_866", 15, 107), ("edition2024/progen_1906_2711_01_late_copy", 11, 170),
                ("edition2024/box_write_in_condition_1391", 3, 201),
                ("combos/closure_created_inside_let_chain_borrows_first_binding", 3, 36)):
    d = rb.Drawing(folder, folder / (p + ".rs.z"))
    b = Body(d, d.bodies[k], list(pointer_targets(d)))
    scopes(b)
    before = list(b.reasons[n])
    run(b)
    assert b.reasons[n] == before
summary()
