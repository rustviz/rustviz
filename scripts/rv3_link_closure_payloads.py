"""A closure returns its local vector as the Ok payload.

The visible move names both the binding and its final destination.
Require the single intervening transfer, the return place and the
closure tail, including its actual success or loop-exhaustion path.
"""
from rv3_contact import anchors, column, on_site
from rv3_link_offers import member
from rv3_link_reused_fields import read
from rv3_link_supplied_refs import moved
from rv3_link_whole_returns import located, origin
from rv3_observe import only
from rv3_paths import check_path, direct_outcome, exhaustion_prefix, loop_result, outcomes
from rv3_receipts import inputs
from rv3_transfers import noncopy, using


def branch(b, case):
    kind, arm, bb, to, j = case
    if kind != "variant" or arm not in ("Continue", "None") or direct_outcome(b, bb, to) != case:
        return
    block = b.blocks[bb]
    e = b.events[j]
    slot = e["input"]
    if (e["k"] != "Assignment" or e["op"] != "Discriminant" or e["place"] != block["tested"]
            or e["at"] != [bb, block["end"][1]-1] or not slot or slot["projection"]
            or not b.scratch(slot["local"]) or block["targets"] != block["checked_targets"]
            or len(block["switch"]) != 2 or dict(block["switch"]).get("0") != to
            or len({to, dict(block["switch"]).get("1"), block["otherwise"]}) != 3
            or block.get("invalid") != [block["otherwise"]]
            or sorted(block["targets"]) != sorted([[z, 0] for _, z in block["switch"]] + [[block["otherwise"], 0]])
            or [v["name"] for v in e["variants"]] != ([arm, "Some"] if arm == "None" else [arm, "Break"])):
        return
    i = only(b.defs[slot["local"]])
    if i is None:
        return
    c = b.events[i]
    h = b.blocks[c["at"][0]]
    s = b.site(i)
    if (c["k"] != "CallResult" or c["place"] != slot or c["at"] != h["end"]
            or c["successor"] != [bb, 0] or [bb, 0] not in h["targets"]
            or h["checked_targets"] != h["targets"] or not b.reaches(i, j) or s["macros"] or b.site(j) != s):
        return
    if arm == "None":
        if loop_result(b, case) == i and c["callee"] == "std::iter::Iterator::next":
            return exhaustion_prefix(b, case)
    elif (c["callee"] == "std::ops::Try::branch" and h["lang"] == "TryBranch"
          and c["type"].startswith("std::ops::ControlFlow<") and s["span"] == s["callsite"]
          and s["lowering"] == ["Desugaring(QuestionMark)"]
          and only(q for q in b.d.hir["question"] if q[4] == b.owner and list(q[:2]) == s["span"])):
        return "?"


def heading(b, bb):
    cases = outcomes(b, bb)
    parts = [branch(b, c) for c in cases]
    if parts == ["?"]:
        return ""
    if parts == ["?", "?"] and b.site(cases[0][4]) != b.site(cases[1][4]):
        return "After two ? operations succeed, "
    if parts == ["When the loop runs out of items, "]:
        return parts[0]


def pair(b, i):
    w = b.events[i]
    s = b.site(i)
    if (w["k"] != "Assignment" or w["op"] != "Aggregate" or w["place"] != dict(local=0, projection=[])
            or w["aggregate"] != dict(adt="Result", kind="enum", name="Ok", variant=0,
                                      fields=["0"], arity=1, constants=[], destructor=False)
            or not only(t for t in b.d.hir["tail"] if list(t[:2]) == s["span"])):
        return
    n = (inputs(b, i) or {}).get(0)
    if n is None:
        return
    a = b.definition(n)
    if a is None or not moved(b, a, n) or member(b, i, n) != tuple(b.site(a)["span"]):
        return
    r = using(b, a)
    if r is None:
        return
    e = b.events[r]
    l = e["place"]["local"]
    v = b.v[l]
    bb, step = w["at"]
    entry = b.raw["source"]
    start, stop = entry["span"]
    if (not noncopy(e) or not noncopy(b.events[n]) or e["move_out"] == b.events[n]["move_out"]
            or e["place"]["projection"] or e["fields"] or not b.root(l) or not v["user"]
            or not v["ty"].startswith("std::vec::Vec<") or v["ty"] != e["type"]
            or b.events[a]["type"] != e["type"] or not w["type"].startswith("std::result::Result<"+e["type"]+", ")
            or b.events[a]["at"] != [bb, step-1] or b.site(a) != b.site(r) or s != b.site(n)
            or b.blocks[bb]["cleanup"] or not b.blocks[bb]["real"]
            or entry["macros"] or entry["span"] != entry["callsite"]
            or not only(t for t in b.d.hir["closure"] if t[0] == start
                        and stop <= s["span"][0] < s["span"][1] <= t[1])
            or only(j for j in b.users[l] if b.events[j]["k"] == "Move") != r):
        return
    for j in (i, a):
        assignment = b.events[j]
        site = b.site(j)
        if (assignment["auto_ref"] or assignment["unsize_slice"] or assignment["fields"]
                or assignment["successor"] is not None or site["span"] != site["callsite"]
                or site["macros"] or site["lowering"] or site["line"] != s["line"]
                or only(b.peers(assignment["at"], "Assignment")) != j):
            return
    for j in (i, n, a, r):
        x = b.events[j]
        local = b.v[x["place"]["local"]]
        if x["repr"] != dict(glue=True, plain=False) or not local["needs_drop"] or local["copy_type"] or local["ref"]:
            return
    return a, r, i, n


def evidence(b, r, cue):
    l = b.events[r]["place"]["local"]
    name = b.root(l)
    text = [("move" if cue else "Move")+f" from {name} to the Ok payload of the return value."]
    full = [f"{name}’s resource has moved.", f"You can’t use {name} until you assign it a new value.",
            "This Vec value isn’t Copy."]
    brief = [name+" moved.", "Unusable until reassigned.", name+" has a non-Copy type."]
    for t in b.overlays[0, l]:
        m = t.m
        if (m.role != "arrow" or m.line != m.end or m.endpoints[1] is not None
                or m.symbols != (name, "caller") or m.lane or m.handle or m.binding
                or not on_site(b, r, m) or column(b, l, m, 0) != name or not check_path(b, r, m, cue)
                or not (move := read(t, cue, text, text))):
            continue
        key = b.binding(m, m.endpoints[0])
        if not key or not origin(b, r, m, key):
            continue
        for u, label in anchors(b, l):
            d = u.m
            if (name == label and d.symbols == (name, "") and d.handle == m.endpoints[0] and d.binding == key
                    and not d.lane and located(b, r, d) and check_path(b, r, d, cue)
                    and (state := read(u, cue, full, brief))):
                return [move, state]


def closure_payloads(b):
    if b.raw["kind"] != "Closure":
        return
    for i in b.defs[0]:
        if b.rows[i]["rule"] or b.reasons[i] or not (events := pair(b, i)):
            continue
        cue = heading(b, b.events[i]["at"][0])
        if cue is not None and (proof := evidence(b, events[1], cue)):
            b.record(events, proof, "closure moves its local vector into the returned Ok payload")
