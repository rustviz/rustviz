"""A column name, an earlier declaration or a single successful route is insufficient."""
from observe_case import Trial, replace, summary
from rv3_link_o_redeclarations import initializer, run
from rv3_observe import only
from rv3_paths import outcomes


def check(name, body, n, group, phrase=None, fail=None):
    x = Trial(run, name, body, n, expect="closing brace of a declaration on a reused column")
    b = x.b
    e = b.events[n]
    l = e["place"]["local"]
    hit, = x.claim[1]
    t = hit[0]
    m = b.by_target[t].m
    key = m.binding
    token = key.start, key.stop
    w = only(j for j in b.defs[l] if initializer(b, j, key, n))
    assert w is not None
    x.detach(0)
    for prop, val in (("role", "fn"), ("end", m.end + 1), ("endpoints", (None, m.handle))):
        x.reject([(x.d.marks, t, replace(m, **{prop: val}))], prop)
    x.wording("scope", "function", 0)
    x.wording(m.column + " ", "another ", 0)
    if phrase:
        x.wording(*phrase, 0)
    for style in (0, 1):
        words = list(m.words)
        words[style] += " " + words[style]
        x.reject([(x.d.marks, t, replace(m, words=words))], "duplicate " + str(style))
    x.reject([(x.d.tokens, m.handle, set(x.d.tokens[m.handle]) - {token})], "missing code token")
    others = [alt for alt in x.d.declared[m.handle] if alt != key]
    x.reject([(x.d.declared, m.handle, others)], "unrelated declaration")
    x.reject([(x.d.marks, t, replace(m, binding=others[0]))], "other same-name binding")
    for alt in others:
        slot = next((s for s in x.d.bodies[alt.body]["sites"].values() if s.get("ends_slot") == alt.local), None)
        if slot:
            x.reject([(slot, "line", m.line)], "ambiguous physical close")
    for table in ("definition", "binding"):
        x.reject([(x.d.hir, table, [h for h in x.d.hir[table] if h[:2] != token])], "missing " + table)
    x.reject([(x.d.hir, group, [])], "no " + group)
    x.reject([(x.raw["vars"][l]["pattern"], "span", [0, 1])], "wrong pattern")
    x.reject([(x.raw["vars"][l], "user", False)], "scratch slot")
    x.reject([(x.raw["vars"][l], "names", [])], "no debug information")
    x.reject([(b.site(n), "ends_slot", 0)], "ends another local")
    x.reject([(b.site(n), "callsite", [0, 1])], "wrong brace")
    x.reject([(b.blocks[e["at"][0]], "real", False)], "invalid end")
    x.change(w, "place", dict(local=0, projection=[]))
    x.change(w, "type", "other")
    x.reject([(b.site(w), "span", [1, 2])], "other writer")
    first = b.events[w]["at"][0]
    if first != e["at"][0]:
        x.reject([(b.blocks[first], "targets", [])], "disconnected write")
    if fail is not None:
        x.reject([(b.blocks[fail], "callee", "returns_normally")], "not an assertion panic")
        x.reject([(b.blocks[fail], "targets", [[e["at"][0], 0]])], "returning bypass")
    for case in outcomes(b, e["at"][0]):
        x.reject([(b.blocks[case[2]], "checked_targets", [])], "unverified branch")
    return x


check("combos/fsm_loop_consume_and_reinit_state", 13, 51, "arm", ("Start", "Middle"))
check("combos/nested_match_guard_before_range_inner", 3, 134, "leg")
check("edition2024/if_let_chain_reused_name", 3, 107, "test", ("false", "true"))
check("edition2024/whole_value_moved_by_chain_953", 4, 196, "test", ("x > 5", "x > 7"))
check("identity_by_mir_local", 9, 73, "let", fail=6)
check("identity_static_columns", 3, 36, "let", fail=2)
check("nfix1_mixed_mut_header", 3, 21, "let", ("Some", "None"))
check("or_pattern_let_shadowed_name", 3, 99, "test")
check("or_pattern_let_shadowed_name", 3, 155, "let")
check("p4_box_join", 3, 29, "let")
check("shapes/v13b_f03_option_mut_juggle", 3, 38, "test")
check("pattern_binding_identity", 3, 15, "let")
check("shared_column_scope_end", 6, 57, "cycle", ("On each pass", "After the loop"))
summary()
