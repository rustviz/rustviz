"""A colliding declaration must not inherit its neighbour's receipt."""
from observe_case import Trial, replace, summary
from rv3_borrows import issue_store
from rv3_calls import call
from rv3_link_branch_ends import decision
from rv3_link_call_ends import formatting_input
from rv3_link_o_reused import run
from rv3_link_phases import reservation
from rv3_observe import only
from rv3_paths import loop_result, outcomes


def probe(name, owner, i, n, index, cue):
    x = Trial(run, name, owner, index)
    b = x.b
    assert x.claim[0] == (index,)
    q = b.events[i]
    l = q["place"]["local"]
    t = b.by_target[x.claim[1][0][0]]
    m = t.m
    d = b.d
    x.detach(0)
    scope = b.events[index]["k"] == "ScopeEnd"
    axis = 1 if scope else 0
    if scope:
        x.detach(axis)
        x.wording("scope", "storage", 0)
        x.reject([(b.site(index), "ends_slot", 0)], "other local at brace")
        x.change(index, "place", q["store"])
    if b.events[index]["k"] == "ReferenceLastUse":
        x.change(index, "also_defines", True)
        x.wording("direct use", "indirect use", 1)
        x.change(index, "place", q["store"])
    x.wording(cue, "another condition", axis)
    for attr, val in (("role", "line"), ("end", m.end+1), ("endpoints", m.endpoints[::-1])):
        x.reject([(d.marks, t.target, replace(m, **{attr: val}))], attr)
    for style in (0, 1):
        for alt in ("", m.words[style] + " " + m.words[style]):
            pair = list(m.words)
            pair[style] = alt
            x.reject([(d.marks, t.target, replace(m, words=pair))], "occurrence " + str(style))
    pos = x.claim[1][axis][0]
    use = b.by_target[pos].m
    h = use.handle
    alt = next(key for key in d.declared[h] if key != use.binding)
    x.reject([(d.marks, pos, replace(use, binding=alt))], "other declaration on this column")
    x.reject([(d.declared, h, {alt})], "declaration not connected")
    x.reject([(d.tokens, h, set())], "no linked use or definition")
    for group in ("use", "definition"):
        x.reject([(d.hir, group, [])], "missing " + group)
    x.reject([(b.site(i), "span", [0, 1])], "wrong operand")
    wrong = dict(local=0, projection=[])
    x.change(only(b.defs[l]), "place", wrong)
    x.change(i, "place", wrong)
    x.change(i, "store", wrong)
    x.change(i, "region", 99999)
    x.change(n, "successor", [0, 0])
    x.change(n, "place", wrong)
    x.reject([(b.raw["loans"][q["loan"]], "place", wrong)], "loan subject")
    x.reject([(b.raw["indexed"], str(q["region"]), "")], "region lost")
    x.reject([(b.raw, "region_exits", [z for z in b.raw["region_exits"]
              if z != [b.events[n]["successor"], q["loan"]]])], "exit lost")
    for c in outcomes(b, q["at"][0]):
        k, to = c[2:4]
        bb = b.blocks[k]
        x.reject([(bb, "checked_targets", [])], "unchecked branch")
        x.reject([(b.blocks[to], "real", False)], "imaginary arm")
        r, a = decision(b, k, to)[1]
        x.change(r, "copy_type", False)
        x.change(r, "ordinal", 1)
        x.change(a, "place", wrong)
        step = loop_result(b, c)
        if step is not None:
            x.reject([(b.blocks[b.events[step]["at"][0]], "lang", "Other")], "not next")
    c = call(b, n)
    x.reject([(c.block, "callee", "other::method")], "other call")
    x.change(c.result, "successor", [0, 0])
    if q["k"] == "Reservation":
        p = reservation(b, i)
        x.change(p.store, "auto_ref", False)
        x.change(p.move, "ordinal", 5)
        x.change(p.activate, "place", wrong)
        x.wording("until", "after", axis)
    else:
        call_dot = only(u for u in b.participants[l] if u.m.role == "call"
                        and u.m.handle == h and u.m.line == use.line)
        for attr, val in (("hit", None), ("binding", alt), ("line", use.line+1), ("role", "dot")):
            x.reject([(d.marks, call_dot.target, replace(call_dot.m, **{attr: val}))], "call " + attr)
        x.wording("borrows", "copies")
        x.wording(cue, "another condition")
        x.reject([(b.site(i), "lowering", [])], "not formatting")
        a = issue_store(b, i)
        x.change(a, "op", "Use")
        flow = formatting_input(b, i, a, c)[1]
        x.change(flow[0], "op", "Use")
        x.change(flow[-1], "ordinal", 2)
        x.change(flow[1], "op", "Use")


repeat = "edition2024/if_let_chain_reused_name"
item = "for_over_iterator_var"
push = "same_name_bindings_1400"
probe(repeat, 3, 7, 42, 7, "Some")
probe(repeat, 3, 62, 97, 97, "n > 0")
probe(item, 3, 123, 167, 125, "after another ends")
probe(item, 3, 123, 167, 176, "after another ends")
probe("typed_loan_holders", 15, 9, 45, 11, "left is true")
probe("combos/nested_match_guard_before_range_inner", 3, 57, 93, 57, "boost is true")
probe("for_tuple_pattern_borrow", 3, 59, 119, 119, "each pass")
probe(push, 3, 32, 38, 38, "Some")
probe(push, 5, 47, 53, 57, "Some")
probe(push, 6, 79, 84, 84, "None then Some")
summary()
