"""Reject damage along either the selected continue path or the for-loop break."""
from observe_case import Trial, replace, summary
from rv3_link_jumps import break_value
from rv3_link_o_latches import run
from rv3_observe import READS, only
from rv3_paths import loop_result, outcomes


def probe(name, owner, index, kind, cue):
    a = Trial(run, name, owner, index, expect="whole value leaves loop body on " + kind)
    b = a.b
    i, r, n = a.claim[0]
    assert b.events[i]["k"] == "DropSite" and b.events[n]["k"] == "ScopeEnd"
    assert b.events[r]["k"] == "RuntimeDrop"
    t, = a.claim[1]
    m = b.by_target[t[0]].m
    j = only(x for x in b.d.hir["jump"] if x[4] == b.owner and x[2] == m.line and x[-1] == kind)
    assert j
    a.detach(0)
    for key, val in (("role", "line"), ("end", m.end + 1), ("endpoints", m.endpoints[::-1])):
        a.reject([(b.d.marks, t[0], replace(m, **{key: val}))], key)
    for old in ("goes out of scope", "dropped", cue):
        a.wording(old, "unrelated", 0)
    for style in (0, 1):
        for alt in ("", m.words[style] * 2, "On this path, " + m.words[style].split(", ", 1)[1]):
            words = list(m.words)
            words[style] = alt
            a.reject([(b.d.marks, t[0], replace(m, words=words))], "occurrence " + str(style))
    for group in ("definition", "cycle", kind, "jump"):
        a.reject([(b.d.hir, group, [])], "no " + group)
    for p, v in ((2, 1), (4, -1), (6, -1), (7, "return")):
        a.reject([(b.d.hir["jump"], b.d.hir["jump"].index(j), j[:p]+(v,)+j[p+1:])], "jump identity")
    wrong = dict(local=0, projection=[])
    drop = b.events[i]
    w = only(b.defs[drop["place"]["local"]])
    a.change(w, "place", wrong)
    for k, v in (("place", wrong), ("initialized", []), ("absent", [drop["place"]]), ("tracked", False),
                 ("replace", True), ("drop_live", False), ("normal", [0, 0]), ("glue_paths", [])):
        a.change(i, k, v)
    op = only(u for u in a.raw["runtime"] if u["runtime"] == b.events[r]["runtime"])
    node = only(u for u in a.raw["runtime_graph"] if u["bb"] == op["runtime"][0])
    for k, v in (("place", wrong), ("fields", ["other"]), ("type", "i8"), ("glue", False)):
        a.reject([(op, k, v)], "runtime " + k)
    a.reject([(node, "cleanup", True)], "cleanup")
    a.reject([(node, "op", "goto")], "missing drop")
    a.change(n, "place", wrong)
    a.reject([(b.site(n), "ends_slot", 0)], "other storage")
    a.reject([(b.site(i), "callsite", [0, 2])], "other brace")
    a.reject([(b.blocks[drop["at"][0]], "real", False)], "imaginary drop")
    current = outcomes(b, drop["at"][0])
    if kind == "break":
        path = [current[-1]]
        a.change(break_value(b, i, j), "constant", False)
        a.change(only(b.peers(b.events[w]["at"], READS)), "move_out", [])
        a.reject([(b.site(i), "lowering", [])], "other lowering")
        step = loop_result(b, path[0])
        a.reject([(b.blocks[b.events[step]["at"][0]], "lang", "Other")], "other loop")
    else:
        a.reject([(b.d.hir, "leg", [])], "no selected arm")
        if "matching Some" in cue:
            path = [c for c in current if c[0] == "variant" and loop_result(b, c) is None]
            a.reject([(b.d.hir, "test", [])], "missing if let")
        else:
            path = [current[-1]]
            a.reject([(b.d.hir, "arm", [])], "missing match arm")
        # A straight continuation to a return would not establish the latch.
        a.reject([(b.blocks[drop["normal"][0]], "targets", [])], "broken backedge")
    for _, _, k, dest, d in path:
        bb = b.blocks[k]
        a.reject([(bb, "checked_targets", [])], "unchecked targets")
        a.reject([(bb, "tested", wrong)], "unrelated switch")
        a.reject([(b.blocks[dest], "real", False)], "unreachable target")
        use = only(b.peers(bb["end"], READS))
        a.change(use, "op", "Call")
        a.change(use, "copy_type", False)
        a.change(use, "ordinal", 3)
        if d is not None:
            a.change(d, "input", wrong)
            a.change(d, "op", "Use")
            a.change(d, "variants", [])
        else:
            a.reject([(bb, "switch", [["9", to] for _, to in bb["switch"]])], "other match")


probe("exit_if_let_local_break", 4, 58, "continue", "matching Some")
probe("exit_if_let_local_break", 4, 80, "continue", "matching Some")
probe("combos/continue_inside_if_let_chain_drops_moved_binding", 3, 110, "continue", "matching Some")
probe("exit_continue_in_match", 4, 45, "continue", "Err")
probe("exit_break_continue_drops", 4, 86, "continue", "3 arm")
probe("exit_loop_body_all_exit", 4, 34, "continue", "other than 5")
probe("loop_break_join_1296", 4, 15, "continue", "other than 3")
probe("for_iterator_drop", 3, 82, "break", "each pass")
probe("for_tuple_pattern_move", 3, 108, "break", "each pass")
summary()
