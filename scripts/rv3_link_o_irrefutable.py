"""A first assignment in an irrefutable if-let, followed by break.

The borrow-checking graph has an extra path past the binding. Insist
on the complete cut of real arrivals, from the entry block through
the sole assignment. Require rustc to retain an unconditional drop
for this exact slot, as well as the assignment and exit receipts.
"""
from rv3_contact import resolved_use
from rv3_destruction import verify_retained
from rv3_inventory import loc
from rv3_link_jumps import break_value, identified, normal
from rv3_link_o_breaksites import STRING
from rv3_link_o_projections import binding
from rv3_link_o_questionends import attached
from rv3_link_o_tempends import checked
from rv3_link_reused_fields import read
from rv3_observe import only
from rv3_overwrites import same_place
from rv3_paths import check_path, outcomes
from rv3_transfers import noncopy, using
from rv3_writes import written


def linear(b, e, pattern, slot):
    """Trace the one execution path. Identify the two extra checked
    successors independently as an unwind and a bypass of the pattern.
    """
    k = e["at"][0]
    trail = [k]
    while k:
        incoming = only(b.pred.get((k, 0), ()))
        if not incoming:
            return
        prev = incoming[0]
        bb = b.blocks[prev]
        if (prev in trail or tuple(bb["end"]) != incoming or not bb["checked"]
                or normal(b, prev) != [[k, 0]]):
            return
        trail.append(prev)
        k = prev
    trace = list(reversed(trail))
    extra = [k for k in trace if not checked(b, k)]
    if len(extra) != 2 or extra[0] != 0:
        return
    for k in extra:
        bb = b.blocks[k]
        if (len(bb["targets"]) != 1 or len(bb["checked_targets"]) != 2
                or bb["targets"] != bb["checked_targets"][:1]):
            return
        other, offset = bb["checked_targets"][1]
        if offset or other in trace:
            return
        if not k:
            if not b.blocks[other]["cleanup"]:
                return
        elif (bb["targets"] != [[slot, 0]] or b.blocks[other]["real"] or b.blocks[other]["cleanup"]
                or b.sites[loc(bb["end"])] != pattern
                or b.blocks[other]["targets"] != [[e["at"][0], 0]]):
            return
    return trace


def arrivals(e, trace, whole):
    return (len(e["arrivals"]) == len(trace)-1
            and {tuple(a["via"]) for a in e["arrivals"]} == {tuple(trace[j:]) for j in range(len(trace)-1)}
            and all(a["whole"] == a["root"] == a["any"] == whole and a["absent"] != whole
                    and not a["parts"] for a in e["arrivals"]))


def retained(b, n):
    e = b.events[n]
    p = e["place"]
    graph = {node["bb"]: node for node in b.raw["runtime_graph"]}
    idx = only(b.peers(e["at"], "RuntimeDrop"))
    if (idx is None or b.rows[idx]["rule"] or b.reasons[idx] or len(graph) != len(b.raw["runtime_graph"])
            or any(k not in graph for node in graph.values() for k in node["targets"])):
        return
    r = b.events[idx]
    # One straight-line runtime body. The drop can be after several
    # statements of its entry block, unlike a drop-flag target.
    entry = graph.get(0)
    if (entry and r["runtime"][0] == 0 and not entry["flag"] and not entry["box"] and not entry["dispatch"]
            and only(k for k, a in graph.items() if not a["cleanup"] and a["op"] == "drop") == 0
            and only(k for k in entry["targets"] if not graph[k]["cleanup"]) is not None
            and r["type"] == STRING and r["place"] == p and not r["fields"] and not r["guard"]
            and not r["saved"] and not r["pointer"] and not r["variant_gate"]
            and verify_retained(b, e, r, graph) == p):
        return idx


def transfer(b, w):
    r = using(b, w)
    if r is None or not noncopy(b.events[r]) or b.site(r) != b.site(w):
        return
    s = b.events[r]
    if (s["type"] == b.events[w]["type"] == STRING and not s["fields"] and not s["place"]["projection"]
            and not b.site(w)["macros"] and not b.site(w)["lowering"] and b.site(w)["span"] == b.site(w)["callsite"]):
        return r, s["place"]["local"]


def initialized(b, n, w, put, edit, loop, jp):
    e = b.events[n]
    slot = e["place"]
    before = b.events[put]
    last = transfer(b, w)
    if (not last or before["normal"] != b.events[w]["at"] or not before["replace"]
            or before["drop_live"] or before["initialized"] or before["absent"] != [slot]
            or before["place"] != slot or b.site(put) != b.site(w)
            or list(b.peers(before["at"], "RuntimeDrop")) or not resolved_use(b, slot["local"], list(edit[6:8]), True)):
        return
    temp = b.definition(last[0])
    prev = transfer(b, temp) if temp is not None else None
    if (not prev or tuple(b.site(temp)["span"]) != edit[10:12] or b.events[temp]["at"][0] != before["at"][0]
            or not resolved_use(b, prev[1], b.site(temp)["span"], True)):
        return
    mid = prev[1]
    j = only(b.defs[mid])
    bound = transfer(b, j) if j is not None else None
    if (not bound or not b.reaches(j, prev[0]) or not b.v[bound[1]]["arg"] or b.defs[bound[1]]
            or b.v[bound[1]]["ty"] != STRING or b.v[mid]["pattern"] != b.site(j)
            or b.v[mid]["source"] != b.site(j) or b.events[j]["at"][0] != before["at"][0]):
        return
    pat = only(h for h in b.d.hir["test"] if h[4] == b.owner and h[6:8] == tuple(b.site(j)["span"]))
    if (not pat or not resolved_use(b, bound[1], list(pat[10:12]), True)
            or not only(h for h in b.d.hir["binding"] if h[:2] == pat[6:8] and h[4:] == (b.root(mid), "value"))
            or not only(h for h in b.d.hir["leg"] if h[4] == b.owner and h[11:15] == pat[:4]
                        and h[7:11] in b.d.hir["if"] and h[-1] == "if" and loop[0] < h[7] < h[0]
                        and h[0] < edit[0] < edit[1] < h[1] == h[8] < jp[0])):
        return
    trace = linear(b, e, b.site(j), before["at"][0])
    if (trace and before["at"][0] in trace and arrivals(e, trace, True)
            and arrivals(before, trace[:trace.index(before["at"][0])+1], False)):
        return b.root(mid), [j, bound[0], temp, prev[0], put, w, last[0]]


def receipts(b, n, w, jp, who):
    l = b.events[n]["place"]["local"]
    for t in b.participants[l]:
        m = t.m
        key = m.binding
        if (not binding(b, key, l) or m.line != jp[2] or not identified(b, l, m)
                or not (name := attached(b, l, m)) or m.symbols[0].partition("@")[0] != name
                or m.symbols[1] or not check_path(b, n, m, "") or tuple(b.site(w)["span"]) not in b.d.tokens[m.handle]
                or not only(h for h in b.d.hir["let"] if h[4:6] == (key.start, key.stop) and h[1] < jp[0])):
            continue
        dot = only(v for v in b.participants[l] if v.m.role == "dot" and v.m.line == b.site(w)["line"]
                   and v.m.handle == m.handle)
        if (not dot or dot.m.symbols != m.symbols or dot.m.binding != key or attached(b, l, dot.m) != name
                or any(not v.m.hit or v.m.lane or not b.d.on_branch(v.m) or b.d.stroke_lanes.get(v.m.id)
                       for v in (t, dot)) or not any(s.handle == m.handle and s.role == "line" and not s.lane
                                                    and s.line <= m.line <= s.end for s, _ in b.d.strokes)):
            continue
        end = read(t, "", [f"Rust drops {name} here."], [f"{name} dropped."])
        start = read(dot, "", [f"{name} receives the value moved from {who}.", f"{name} now owns a String."],
                     [f"Store the value moved from {who} in {name}.", f"{name} owns a String."])
        if end and start:
            yield [end, start]


def run(b):
    br = only(b.defs[0])
    if br is None or not b.events[br].get("unit") or b.events[br]["place"]["projection"]:
        return
    jp = only(h for h in b.d.hir["jump"] if h[4] == b.owner and h[-1] == "break"
              and h[:2] == tuple(b.site(br)["span"]))
    if not jp or jp[2] != jp[3]:
        return
    loop = only(h for h in b.d.hir["cycle"] if h[4:6] == (b.owner, jp[6]) and h[:4] in b.d.hir["tail"])
    if not loop or b.d.hir["exits"].count(jp[:4] + loop[:4]) != 1:
        return
    for n in b.kind["DropSite"]:
        e = b.events[n]
        p = e["place"]
        l = p["local"]
        k = e["at"][0]
        if (b.rows[n]["rule"] or b.reasons[n] or e["replace"] or p["projection"] or not b.root(l)
                or b.v[l]["ty"] != STRING or not b.v[l]["needs_drop"] or not e["drop_live"] or not e["tracked"]
                or not e["glue"] or not [p] == e["glue_paths"] == e["absent"] == e["initialized"]
                or e["at"] != b.blocks[k]["end"] or not e["normal"] or normal(b, k) != [e["normal"]]
                or not checked(b, k) or outcomes(b, k) or b.events[br]["at"][0] != k or break_value(b, n, jp) != br
                or b.v[l]["source"]["span"][1] >= loop[0] or b.site(n)["macros"] or b.site(n)["lowering"]
                or not only(h for h in b.d.hir["body"] if h[4] == b.owner and h[1] == b.site(n)["span"][1]
                            and h[0] < loop[0] < jp[0] < jp[1] < loop[1] < h[1])):
            continue
        w = only(b.defs[l])
        put = only(i for i in b.users[l] if b.events[i]["k"] == "DropSite" and i != n and same_place(b, i) == w)
        if w is None or put is None or not b.reaches(w, n) or not (edit := written(b, w)):
            continue
        rt = retained(b, n)
        proof = initialized(b, n, w, put, edit, loop, jp)
        if rt is not None and proof:
            who, via = proof
            if hit := only(receipts(b, n, w, jp, who)):
                b.record([n, rt], hit, "whole assignment on every executable path to break",
                         via=[br, *via], rows={jp[2]: "tail loop exits the function with this assignment intact"})
