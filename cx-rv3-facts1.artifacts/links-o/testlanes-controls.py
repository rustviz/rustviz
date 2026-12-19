"""A cut in a later test, at a match guard or on a failed let pattern."""
from observe_case import Trial, only, replace, summary
from rv3_borrows import issue_store
from rv3_calls import call
from rv3_end_origins import switch
from rv3_inventory import loc
from rv3_link_branch_ends import decision
from rv3_link_o_testlanes import run
from rv3_link_o_fallthrough import returns_some
from static_cases import runtime_rejected
from rv3_link_phases import reservation
from rv3_observe import LEND, READS
from rv3_paths import outcomes
from rv3_transfers import using
from rv3_words import clauses


def check(program, owner, n, mode, phrase):
    joint = mode == "paired"
    reason = "mutable loan through a guard call" if joint else "loan ends at a " + mode
    x = Trial(run, program, owner, n, expect=reason)
    b = x.b
    e = b.events[n]
    i = only(j for kind in LEND for j in b.kind[kind] if b.events[j]["loan"] == e["loan"])
    q = b.events[i]
    a = issue_store(b, i)
    target = x.claim[1][-1][0]
    m = b.by_target[target].m
    assert set(x.claim[0]) == ({i, n} if joint else {n})
    assert all(k == target for k, *_ in x.claim[1])
    x.detach(0)
    x.wording(" ends", " continues", 0)
    x.wording("mutable", "unknown", 0)
    x.wording(phrase, "different", 0)
    x.reject([(b.d.stroke_lanes, m.id, "other")], "stroke")
    for key, val in (("role", "call"), ("lane", ""), ("end", m.end + 1),
                     ("endpoints", m.endpoints[::-1]), ("words", [s + " " + s for s in m.words])):
        x.reject([(x.d.marks, target, replace(m, **{key: val}))], key)
    for field in ("use", "definition", "binding"):
        x.reject([(x.d.hir, field, [])], field)
    x.change(i, "region", 99999)
    x.change(i, "store", dict(local=0, projection=[]))
    x.change(i, "kind", "Mut { kind: Default }" if q["kind"] == "Shared" else "Shared")
    x.change(a, "op", "Use")
    x.change(a, "type", "&Other")
    x.change(n, "place", q["store"])
    x.change(n, "imaginary", True)
    x.change(n, "successor", [0, 0])
    x.reject([(b.raw["loans"][q["loan"]], "place", q["store"])], "other loan")
    x.reject([(b.raw["indexed"], str(q["region"]), "")], "region gap")
    x.reject([(b.raw, "region_exits", [v for v in b.raw["region_exits"]
                                      if v != [e["successor"], e["loan"]]])], "missing cut")
    x.reject([(b.site(n), "macros", [["test", "other"]])], "callsite")
    if b.root(q["store"]["local"]):
        x.wording("created for ", "passed to ", 0)
        slot = b.v[q["store"]["local"]]
        x.reject([(slot, "user", False)], "unnamed holder")
        x.reject([(slot["source"], "span", [0, 1])], "holder site")
    if q["k"] == "Reservation":
        seq = reservation(b, i)
        x.change(seq.activate, "place", q["store"])
        x.change(seq.store, "auto_ref", False)
        x.change(seq.move, "ordinal", 99)
    path = list(outcomes(b, e["at"][0]))
    if switch(b, n):
        path.append(decision(b, e["at"][0], e["successor"][0])[0])
    for case in path:
        read, made = decision(b, *case[2:4])[1]
        x.change(read, "ordinal", 2)
        x.change(read, "copy_type", False)
        x.change(read, "op", "Call")
        x.reject([(b.blocks[case[2]], "tested", dict(local=0, projection=[]))], "tested")
        if case[0] == "variant":
            x.change(made, "op", "Use")
            x.change(made, "variants", [])
            x.change(made, "input", dict(local=0, projection=[]))
    if mode == "let-else cleanup":
        for name in ("failure", "initializer"):
            x.reject([(x.d.hir, name, [])], name)
        x.reject([(b.sites[loc(e["successor"])], "callsite", [0, 1])], "cleanup location")
        branch = b.blocks[e["at"][0]]
        x.reject([(branch, "checked_targets", [])], "checked targets")
        x.wording("matches None", "matches Some", 0)
        return x
    h = b.owner, m.lane.split("/")[-1]
    leg = x.d.legs[h]
    x.reject([(x.d.legs, h, (*leg[:-1], "else"))], "wrong leg")
    if "/" in m.lane:
        outer = b.owner, m.lane.split("/")[0]
        x.reject([(x.d.legs, outer, (0, 1, *x.d.legs[outer][2:]))], "nesting")
    if leg[-1] == "if":
        x.reject([(x.d.hir, "test", [])], "missing pattern")
    if mode == "pattern transfer":
        w = only(b.peers(e["at"], "Assignment"))
        v = b.v[b.events[w]["place"]["local"]]
        x.reject([(v["pattern"], "span", [0, 1])], "different binding")
        x.change(w, "type", "Other")
        x.change(w, "op", "Other")
        u = using(b, w)
        if u is not None:
            x.change(u, "place", dict(local=b.events[u]["place"]["local"], projection=[]))
            x.change(u, "ordinal", 1)
        return
    if mode == "later test edge":
        read, test = decision(b, e["at"][0], e["successor"][0])[1]
        operand = only(b.peers(b.events[test]["at"], READS))
        x.change(test, "operator", "Lt")
        x.change(operand, "ordinal", 1)
        x.change(operand, "type", "Other")
        x.change(operand, "copy_type", False)
        x.change(b.definition(operand), "callee", "foo::other")
        for name in ("literal", "operation"):
            x.reject([(x.d.hir, name, [])], name)
        x.wording("> 1", "< 1", 0)
        return
    if mode == "guard call" or joint:
        x.reject([(x.d.hir, "guard", [])], "guard")
    c = call(b, n)
    x.change(c.result, "successor", [0, 0])
    x.change(c.result, "callee", "other::callee")
    x.reject([(c.block, "call_source", "OverloadedOperator")], "implicit call")
    x.reject([(x.d.hir, "application", [])], "application")
    x.wording(c.function, "other", 0)
    if joint:
        k, j = q["at"]
        reborrow = only(b.peers([k, j + 1], "Reservation"))
        seq = reservation(b, reborrow)
        assert seq.invoke.result == c.result
        x.change(reborrow, "place", q["place"])
        x.change(seq.activate, "place", q["store"])
        x.change(seq.move, "ordinal", 99)
        x.change(seq.store, "auto_ref", False)
        for name in ("address", "editable", "argument"):
            x.reject([(x.d.hir, name, [])], name)
        x.wording("requires mut", "does not require mut", 0)
        assert i in x.claim[0] and n in x.claim[0] and len(x.claim[1]) == 2
        for style, ((s, _), (t, _)) in enumerate(zip(x.claim[1][0][1:], x.claim[1][1][1:], strict=True)):
            words = list(m.words)
            parts = list(clauses(words[style]))
            parts[s], parts[t] = parts[t], parts[s]
            words[style] = " ".join(parts)
            x.reject([(x.d.marks, target, replace(m, words=words))], "end before start")
        for seq, (s, _), (t, _) in zip(b.by_target[target].words, x.claim[1][0][1:], x.claim[1][1][1:], strict=True):
            assert s != t and seq[s][0] == seq[t][0]


chain = "edition2024/chain_multiline_split_1291"
check(chain, 5, 17, "later test call", "matches Some")
check(chain, 8, 28, "later test call", "b is false")
check(chain, 12, 21, "guard call", "matches Some")
check("edition2024/opaque_fork_end_1884", 10, 38, "later test call", "for r")
check("edition2024/progen_1906_edge_holders", 5, 15, "let-else cleanup", "of o")
check("known_bugs/1626_repoint_return_let_else", 3, 16, "let-else cleanup", "of a")
check("ref_pattern_whole_880", 4, 123, "pattern transfer", "matches Some")
check("edition2024/rv3_1955_06", 11, 20, "pattern transfer", "Some arm")
for example, n in ((10, 31), (27, 27)):
    check(f"geometry_1907/rv3_1907_1127_{example}_arrow_along_leg", 3, n, "later test edge", "matching Some")
for n, tag in ((30, "Y"), (32, "Y"), (58, "X"), (60, "X")):
    check("rv3_1957_shared_payload_swap", 16, n, "paired", "matches " + tag)

# Even if this function only returns Some, rustc checks the None
# destination. Check the exact transition after temporary cleanup.
x = check("edition2024/progen_1906_1127_46_invalid_state", 6, 68, "let-else cleanup", "of s3")
assert returns_some(x.b, 66, x.b.events[66]["input"])
runtime_rejected(x, "When Rust matches None, ", "Rust matches None at runtime, so ")
entry = x.b.sites[loc([13, 1])]
x.reject([(entry, "callsite", [0, 1])], "macro outside failure")
x.reject([(entry, "macros", [["other", "println"]])], "different expansion")
x.reject([(x.d.hir, "application", [])], "formatter expression")
x.reject([(x.d.hir, "stmt", [])], "formatter statement")
x.change(90, "callee", "other::display")
x.reject([(x.b.site(90), "macros", [])], "missing expansion")
check("struct_update_after_return_1530", 13, 24, "let-else cleanup", "of s")
summary()
