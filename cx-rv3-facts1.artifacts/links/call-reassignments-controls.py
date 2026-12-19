"""Call, ordinal, assignment and prior occupant must all be real."""
from observe_case import Trial, only, replace, summary
from rv3_link_call_writes import old_value
from rv3_link_call_reassignments import call_reassignments, previous, source


def check(f, o, n):
    t = Trial(call_reassignments, f, o, n)
    b = t.b
    u, j, i = t.claim[0]
    read, c, d = source(b, i)
    assert (j, u) == (read, c.result)
    for ix, (target, *bounds) in enumerate(t.claim[1]):
        t.detach(ix)
        m = b.by_target[target].m
        for key, val in (("end", m.line + 1), ("role", "title"),
                         ("symbols", ("other", "")), ("endpoints", (None, None))):
            t.reject([(b.d.marks, target, replace(m, **{key: val}))], key)
        if m.lane:
            t.reject([(b.d.marks, target, replace(m, lane=""))], "erased leg")
        for style, (at, width) in enumerate(bounds):
            for x in range(at, at + width):
                cue, text = b.by_target[target].words[style][x]
                words = list(m.words)
                words[style] = words[style].replace(cue + text, "Other event.")
                t.reject([(b.d.marks, target, replace(m, words=words))], "sentence " + str(style))
        if m.role == "dot":
            t.reject([(b.d.tokens, m.handle, set())], "binding and operand")
    for key in ("operation", "use", "application"):
        t.reject([(b.d.hir, key, [])], key)
    t.reject([(b.site(i), "callsite", [3, 5])], "callsite")
    t.change(u, "successor", [0, 0])
    t.change(u, "callee", "other")
    t.change(u, "type", "u8")
    t.change(j, "move_out", [])
    t.change(j, "copy_type", True)
    t.change(j, "ordinal", 2)
    t.change(i, "type", "u8")
    t.change(i, "unsize_slice", True)
    t.change(d, "tracked", False)
    t.change(d, "replace", False)
    t.change(d, "normal", [0, 0])
    t.change(d, "arrivals", [])
    t.change(d, "drop_live", not b.events[d]["drop_live"])
    if b.events[d]["drop_live"]:
        _, run = old_value(b, c, i)
        retained = only(e for e in t.raw["runtime"] if dict(e, k="RuntimeDrop") == b.events[run])
        t.reject([(retained, "glue", False)], "runtime glue")
        t.reject([(retained, "cleanup", True)], "cleanup only")
        if "guard" in t.claim[2]:
            t.reject([(b.d.hir, "guard", [])], "missing guard")
        else:
            t.wording("first reassignment", "second reassignment", 0)
    else:
        prior = previous(b, i, d)
        t.change(prior, "move_out", [])
        t.change(prior, "copy_type", True)
        t.change(d, "absent", [])
        t.change(d, "initialized", [b.events[i]["place"]])
    return t


f = "rv3_issues/1723_five_calls_one_line"
check(f, 4, 3)
check(f, 4, 9)
check(f, 4, 20)
check(f, 4, 27).wording("fourth reassignment", "third reassignment", 0)
check("rv3_mf2_staging_occurrences", 15, 11)
check("known_bugs/1586_cond_last_use_repointed_after", 3, 19).wording("is true", "is false", 1)
check("known_bugs/1586_cond_last_use_repointed_after", 5, 20).wording("0 arm", "1 arm", 0)
check("shapes/v13_s22_shadow_in_loop_call", 4, 23)
check("take_and_return", 4, 7)
check("match_guard_assign_then_move_603", 4, 11).wording("matches Some", "matches None", 1)
check("match_guard_assigns_247", 3, 26)
check("rv3_issues/1795_two_failing_guards_assign", 3, 27).wording("0 matches", "1 matches", 0)
summary()
