"""Destruction of an owned accumulator on failure of a question mark.

A reservation can change the contents of the vector on a completed
iteration. Prove continued initialization of its slot, without assuming
that the vector still has its original value. Two different residuals
may also arrive at a single destructor. That needs both receipts.
"""
from rv3_borrows import erased
from rv3_boundaries import edges
from rv3_calls import call
from rv3_inventory import loc
from rv3_link_call_ends import continuous
from rv3_link_o_cycles import header
from rv3_link_o_latches import selection
from rv3_link_o_normal import retained
from rv3_link_o_questionends import attached, failure_lane, transfer
from rv3_link_o_tempends import checked
from rv3_link_patterns import path_to
from rv3_link_phases import reservation
from rv3_link_try import alternatives, operator
from rv3_observe import LEND, WRITERS, only, quote
from rv3_paths import check_path, outcomes
from rv3_transfers import payload


def destruction(b, n):
    """One whole live value, one retained destructor and its StorageDead."""
    e = b.events[n]
    p = e["place"]
    l = p["local"]
    v = b.v[l]
    k = e["at"][0]
    if (p["projection"] or not b.root(l) or not v["user"] or v["guard_ref"] or v["arg"] or not v["needs_drop"]
            or not e["normal"] or not checked(b, k) or b.blocks[k]["end"] != e["at"]
            or edges(b, e["at"]) != [tuple(e["normal"])] or not e["drop_live"] or e["absent"]
            or e["initialized"] != [p] or e["glue_paths"] != [p] or e["drop_origins"] or not e["arrivals"]
            or any(not x["whole"] or not x["root"] or not x["any"] or x["absent"] or x["parts"]
                   or not x["via"] or x["via"][-1] != k for x in e["arrivals"])):
        return
    end = only(b.peers(e["normal"], "ScopeEnd", p))
    if (end is None or b.rows[end]["rule"] or b.reasons[end] or b.site(end).get("ends_slot") != l
            or b.site(n)["macros"] or b.site(end) != dict(b.site(n), ends_slot=l)
            or not checked(b, e["normal"][0])):
        return
    actual = only(b.peers(e["at"], "RuntimeDrop"))
    if actual is None or b.events[actual]["guard"]:
        return
    graph = {r["bb"]: r for r in b.raw["runtime_graph"]}
    pair = retained(b, n, graph)
    if not pair or pair[0] != "whole" or len(graph) != len(b.raw["runtime_graph"]):
        return
    run, = pair[1]
    r = b.events[run]
    node = graph[r["runtime"][0]]
    if (r["place"] == p and not r["fields"] and r["glue"] and not r["cleanup"]
            and node["op"] == "drop" and node["at"] == e["at"] and not node["flag"] and not node["dispatch"]
            and not node["box"] and all(z in graph for z in node["targets"])
            and only(z for z in node["targets"] if not graph[z]["cleanup"]) is not None
            and b.site(n) == b.site(run) and all(b.rows[j]["lane"] == "normal" for j in (n, end, run))):
        return end, run


def failure(b, n, c, through):
    """Trace this call to the checked Break edge and residual conversion."""
    arms = alternatives(b, c)
    if not arms or not checked(b, c.block["end"][0]):
        return
    ok, err, test = arms
    success, case = (payload(b, a[1])[0] for a in (ok, err))
    if (not selection(b, case) or not selection(b, success) or test[1] != case[4]
            or not checked(b, case[2]) or not b.d.source[slice(*c.site["span"])].endswith(b"?")):
        return
    stub = b.blocks[case[3]]
    nxt = b.events[err[0]]["at"][0]
    if (not stub["real"] or not stub["checked"] or stub["cleanup"] or stub["end"] != [case[3], 0]
            or stub["targets"] != [[nxt, 0]] or stub["checked_targets"] != [[nxt, 0], [success[3], 0]]
            or not checked(b, nxt) or b.pred[nxt, 0] != {tuple(stub["end"])}):
        return
    dest = n
    if through:
        # The shared destructor has no single reaching definition of
        # the return slot. Its two incoming edges do, independently.
        dest = only(j for j in b.kind["ScopeEnd"] if b.events[j]["place"] == b.events[err[0]]["place"]
                    and b.site(j)["span"] == b.site(err[0])["span"]
                    and b.site(j).get("ends_slot") == b.events[j]["place"]["local"])
        if dest is None:
            return
        last = b.events[dest]["at"][0]
        if (not checked(b, last) or b.blocks[last]["targets"] != [[b.events[n]["at"][0], 0]]
                or b.events[dest]["place"]["projection"] or case not in outcomes(b, last)):
            return
    route = transfer(b, c, err, case, dest)
    if not route or not path_to(b, route[-1], n):
        return
    end = b.events[route[-1]]
    if end["at"][0] != nxt or not end["successor"] or end["at"] != b.blocks[nxt]["end"]:
        return
    if through and end["successor"] != [last, 0]:
        return
    return success, case, [*ok, *err, *test, *route, *([dest] if through else [])]


def reservation_path(b, i, l):
    ph = reservation(b, i)
    if not ph:
        return
    c = ph.invoke
    key = only(k for k in b.addressed.values() if k.body == b.body and k.local == l)
    if not key or key.name != b.root(l) or [key.start, key.stop] != b.v[l]["source"]["span"]:
        return
    use = only(h for h in b.d.hir["use"] if h[4] == b.owner and h[-1] == key.name
               and list(h[:2]) == b.site(i)["span"] and key.start <= h[5] < h[6] == key.stop)
    if (not use or b.d.source[key.start:use[5]].strip() != b"mut"
            or not only(h for h in b.d.hir["definition"] if h[4] == b.owner
                        and h[:2] == use[5:7] and h[-1] == key.name)
            or not only(h for h, k in b.addressed.items() if k == key
                        and {use[:2], use[5:7]} <= b.d.tokens.get(h, set()))):
        return
    if (ph.method() and c.target() == "push" and c.block["callee"] == "std::vec::Vec::<T, A>::push"
            and c.args.get(1) == ph.move and b.events[i]["place"] == dict(local=l, projection=[])
            and b.source(i) == b.root(l) and b.site(i)["span"] == b.site(i)["callsite"]
            and checked(b, c.block["end"][0]) and ph.end is not None and continuous(b, i, ph.end)):
        return ph


def initialized(b, n, w, phases):
    """Backwards over every normal incoming edge, stopping at Vec::new."""
    e = b.events[n]
    l = e["place"]["local"]
    start = b.events[w]
    todo = [tuple(e["at"])]
    visited = set()
    found = False
    while todo:
        pt = todo.pop()
        if pt in visited:
            continue
        visited.add(pt)
        k, offset = pt
        prevs = [(k, offset-1)] if offset else b.pred.get(pt)
        if not prevs or pt == (0, 0):
            return
        for prev in prevs:
            if prev == tuple(start["at"]):
                if list(pt) != start["successor"]:
                    return
                found = True
                continue
            for j in b.at.get(loc(prev), ()):
                a = b.events[j]
                if a["place"]["local"] != l:
                    continue
                if a["k"] in WRITERS | {"Move", "ScopeEnd", "DropSite"}:
                    return
                if a["k"] in LEND and j not in phases:
                    return
            todo.append(prev)
    return found


def accumulates(b, n):
    p = b.events[n]["place"]
    l = p["local"]
    v = b.v[l]
    w = only(b.defs[l])
    if w is None or not v["ty"].startswith("std::vec::Vec<") or not (make := call(b, w)):
        return
    e = b.events[w]
    if (e["k"] != "CallResult" or make.result != w or not make.written or make.args
            or make.target() != "Vec::new" or make.block["callee"] != "std::vec::Vec::<T>::new"
            or e["place"] != p or v["ty"] != erased(e["type"]) or not checked(b, e["at"][0])
            or not e["successor"] or edges(b, e["at"]) != [tuple(e["successor"])]
            or not only(h for h in b.d.hir["initializer"] if h[4] == b.owner and h[:2] == make.written[:2]
                        and h[10:12] == tuple(v["source"]["span"]))):
        return
    phases = {}
    via = [w]
    for i in b.users[l]:
        if b.events[i]["k"] in LEND:
            ph = reservation_path(b, i, l)
            if not ph:
                return
            phases[i] = ph
            via += [*ph.cuts(), ph.invoke.result, ph.end]
    if phases and initialized(b, n, w, phases):
        return phases, via


def interrupted(b, phases, c, success, case):
    """The reservation ends without activation on this failure."""
    ph = only(p for p in phases.values() if p.invoke.argument(1)
              and p.invoke.argument(1)[:2] == tuple(c.site["span"]))
    if not ph or success not in outcomes(b, ph.invoke.block["end"][0]):
        return
    q = b.events[ph.reserve]
    end = only(j for j in b.kind["LoanEnd"] if b.events[j]["loan"] == q["loan"]
               and b.events[j]["at"] == [case[3], 0])
    if (end is not None and b.events[end]["successor"] in b.blocks[case[3]]["targets"]
            and not b.events[end]["imaginary"] and continuous(b, ph.reserve, end)):
        return end


def receipt(b, n, t, c, phase, loan, header_text, shared):
    m = t.m
    l = b.events[n]["place"]["local"]
    label = attached(b, l, m)
    if (not label or not m.hit or m.line != c.site["line"] or not failure_lane(b, m, c)
            or bool(m.lane) == shared or b.d.stroke_lanes.get(m.id, "") != m.lane
            or b.d.before_binding(m.binding, tuple(b.events[phase]["at"]))
            or not check_path(b, phase, m, header_text) or any(h == "On this path, " for seq in t.words for h, _ in seq)):
        return
    full = [label + " goes out of scope.", "Its resource is dropped."]
    short = [full[0], "Resource dropped."]
    if loan is not None and not shared:
        if not check_path(b, loan, m, header_text):
            return
        stem = "the mutable borrow of " + label + " ends"
        full.insert(0, stem + " here.")
        short.insert(0, stem + ".")
    hit = t.match([quote(x) for x in full], [quote(x) for x in short])
    if not hit:
        return
    for words, (start, count) in zip(t.words, hit[1:], strict=True):
        if (words[start][0] != header_text or start+count != len(words) or not shared and start
                or any(head for head, _ in words[start+1:]) or words.count(words[start]) != 1):
            return
    return hit


def witnesses(b, n, prepared):
    phases, via = prepared
    k = b.events[n]["at"][0]
    if b.raw["kind"] != "Closure" or b.site(n)["lowering"] or b.source(n) != "}":
        return
    conditions = outcomes(b, k)
    if len(conditions) == 2:
        lap, cut = conditions
        loop = header(b, lap)
        if not loop or not loop[1] or lap[1] != "Some" or cut[:2] != ("variant", "Break"):
            return
        origin = only(b.defs[b.events[cut[4]]["input"]["local"]])
        if origin is None or not (op := operator(b, origin)):
            return
        c, arg, made = op
        info = failure(b, n, c, False)
        if not info or info[1] != cut or not loop[0][0] <= c.site["span"][0] < c.site["span"][1] <= loop[0][1]:
            return
        success, case, route = info
        loan = interrupted(b, phases, c, success, case)
        if loan is None and not all(success in outcomes(b, ph.invoke.block["end"][0]) for ph in phases.values()):
            return
        text = "On each pass where ? fails, "
        hit = only(h for t in b.participants[b.events[n]["place"]["local"]]
                   if (h := receipt(b, n, t, c, route[-1], loan, text, False)))
        if hit:
            yield [hit], [*via, *loop[2], made, arg, origin, *route], loan
    elif not conditions and len(phases) == 2:
        calls = sorted((op for j in b.kind["CallResult"] if (op := operator(b, j))), key=lambda x: x[0].site["span"])
        if len(calls) != 2:
            return
        legs = []
        hits = []
        incoming = set()
        heads = ["When ? takes the early exit, ", "When one ? succeeds and the next fails, "]
        for (c, arg, made), text in zip(calls, heads, strict=True):
            info = failure(b, n, c, True)
            if not info:
                return
            success, case, route = info
            stop = interrupted(b, phases, c, success, case)
            mark = route[-1]
            if (stop is None or outcomes(b, c.block["end"][0]) != legs
                    or outcomes(b, b.events[mark]["at"][0]) != [*legs, case]):
                return
            hit = only(h for t in b.participants[b.events[n]["place"]["local"]]
                       if (h := receipt(b, n, t, c, mark, stop, text, True)))
            if not hit:
                return
            hits.append(hit)
            incoming.add(tuple(b.blocks[b.events[mark]["at"][0]]["end"]))
            via.extend([made, arg, c.result, *route, stop])
            legs.append(success)
        if (len(incoming) == 2 and incoming == b.pred[k, 0] and hits[0][0] != hits[1][0]
                and b.by_target[hits[0][0]].m.line < b.by_target[hits[1][0]].m.line):
            yield hits, via, None


def run(b):
    if b.raw["kind"] != "Closure" or not b.d.hir["question"]:
        return
    for n in b.kind["DropSite"]:
        if b.rows[n]["rule"] or b.reasons[n] or not (close := destruction(b, n)) or not (proof := accumulates(b, n)):
            continue
        data = only(witnesses(b, n, proof))
        if data:
            hits, via, loan = data
            ids = [n, *close]
            if loan is not None and not b.rows[loan]["rule"] and not b.reasons[loan]:
                ids.append(loan)
            b.record(ids, hits, "early destruction of the vector on question failure", via=list(dict.fromkeys(via)))
