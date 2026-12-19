"""Destruction and scope ends on specific checked exits.

A short side stroke can connect a return dot to the owning column even
without an ordinary HIR arm. Require the exact geometry, unique written
return and guard on that edge. A Boolean constant can have two checked
successors. Only the conditional statement is evidence for either one.
"""
from math import isclose

from rv3_boundaries import edges
from rv3_contact import column, on_site, resolved_use
from rv3_departures import routes
from rv3_destruction import subject_name, whole
from rv3_link_branch_ends import decision
from rv3_link_exits import endpoint
from rv3_link_o_boxonly import allocation, receipt
from rv3_link_o_normal import retained
from rv3_link_o_projections import binding
from rv3_link_payloads import agreement
from rv3_observe import READS, WRITERS, only, quote
from rv3_paths import check_path, direct_outcome, loop_result, outcomes, written_row
from rv3_transfers import using
from rv3_writes import written


def side(b, m):
    """One line or the centerline of the two parallel sides ends on the dot."""
    if (not m.lane or "/" in m.lane or (b.owner, m.lane) in b.d.legs
            or b.d.stroke_lanes.get(m.id, m.lane) != m.lane):
        return False
    at = b.d.baselines.get(m.line)
    axis = b.d.axes.get(m.handle)
    group = only(el for el in b.d.panel.iter() if el.get("data-rv-id") == m.id)
    if (not at or not axis or group is None or group.get("transform") or group.get("data-hash") != m.handle
            or b.d.physical.get(int(group.get("data-rv-line", 0))) != m.line):
        return False
    circle = only(e for e in group if e.tag.rsplit("}", 1)[-1] == "circle")
    if circle is None or circle.get("transform"):
        return False
    x, y = float(circle.get("cx", "nan")), float(circle.get("cy", "nan"))
    if x == axis or y + 5 != at:
        return False
    strokes = []
    for s, line in b.d.strokes:
        if s.role != "branch_line" or s.handle != m.handle or s.lane != m.lane:
            continue
        if (s.line != m.line or s.end != m.line or line.get("transform")
                or line.tag.rsplit("}", 1)[-1] != "line"):
            return False
        strokes.append(tuple(float(line.get(k, "nan")) for k in ("x1", "y1", "x2", "y2")))
    if len(strokes) not in (1, 2):
        return False
    if len(strokes) == 2:
        a, z = strokes
        if (a == z or not isclose(a[0] - a[2], z[0] - z[2]) or not isclose(a[1] - a[3], z[1] - z[3])
                or any(abs(u - v) > 4 for u, v in zip(a, z, strict=True))):
            return False
    u, v, dx, dy = (sum(xs) / len(xs) for xs in zip(*strokes, strict=True))
    return (isclose(u, axis) and isclose(v + 10, y) and isclose(x, dx) and isclose(y, dy)
            and only(t.m for t in b.lines[m.line] if t.m.role == "dot"
                     and t.m.handle == m.handle and t.m.lane == m.lane) == m)


def checked(b, case):
    kind, value, k, z, _ = case
    bb = b.blocks[k]
    if (not bb["checked"] or not bb["real"] or bb["cleanup"] or not b.blocks[z]["real"]
            or bb["checked_targets"] != bb["targets"] or [z, 0] not in bb["targets"]
            or direct_outcome(b, k, z) != case):
        return
    if kind == "bool" and (len(bb["switch"]) != 1 or bb["switch"][0][0] != "0"
                           or len(bb["targets"]) != 2 or bb["otherwise"] == bb["switch"][0][1]
                           or bb["targets"] != [[bb["switch"][0][1], 0], [bb["otherwise"], 0]]):
        return
    test = decision(b, k, z)
    if not test or test[0] != case:
        return
    r, j = test[1]
    op = b.events[j]
    if kind == "bool" and op.get("bool") is not None:
        site = b.site(j)
        if (op["op"] != "Use" or op["bool"] != (b.source(j) == "true")
                or b.source(j) not in ("true", "false") or site["span"] != site["callsite"]
                or site["macros"] or not only(h for h in b.d.hir["literal"]
                                             if h[4] == b.owner and list(h[:2]) == site["span"])):
            return
        return "the Boolean constant tests " + str(value).lower(), [r, j]
    if kind == "bool" and op["op"] == "Use":
        n = using(b, j)
        if n is None or b.events[n]["k"] != "Copy" or b.events[n]["place"]["projection"]:
            return
        l = b.events[n]["place"]["local"]
        if (not b.root(l) or b.v[l]["ty"] != "bool" or b.source(j) != b.root(l)
                or not resolved_use(b, l, b.site(j)["span"], True)):
            return
        return b.root(l) + " is " + str(value).lower(), [r, j, n]
    if kind == "bool" and op["k"] == "CallResult":
        if (op["callee"] != "std::string::String::is_empty" or not b.source(j).endswith(".is_empty()")
                or not b.blocks[op["at"][0]].get("method") or op["arity"] != 1):
            return
        return b.source(j) + " is " + str(value).lower(), [r, j]
    if kind == "variant" and value == "Some" and (n := loop_result(b, case)) is not None:
        return "pass", [r, j, n]


def parameters(b, dep, cases):
    """A match on a Boolean parameter, optionally followed by a failing let true."""
    if not cases or len(cases) > 2 or [c[:2] for c in cases] != [("bool", True), ("bool", False)][:len(cases)]:
        return
    via, labels, lanes = [], [], []
    for pos, case in enumerate(cases):
        _, value, k, z, _ = case
        bb = b.blocks[k]
        p = bb.get("tested")
        if (not p or p["projection"] or not bb["checked"] or not bb["real"] or bb["cleanup"]
                or bb["checked_targets"] != bb["targets"] or not b.blocks[z]["real"]
                or [z, 0] not in bb["targets"] or direct_outcome(b, k, z) != case):
            return
        l = p["local"]
        n = only(b.peers(bb["end"], READS))
        name = b.root(l)
        if (not name or n is None or not b.v[l]["arg"] or b.v[l]["ty"] != "bool" or b.defs[l]
                or b.events[n]["k"] != "Copy" or b.events[n]["op"] != "SwitchInt"
                or b.events[n]["place"] != p or b.events[n]["type"] != "bool" or not b.events[n]["copy_type"]
                or b.site(n)["macros"] or b.site(n)["span"] != b.site(n)["callsite"]):
            return
        x, y = b.site(n)["span"]
        if pos == 0:
            leg = only(h for h in b.d.hir["leg"] if h[4] == b.owner and h[-1] == "match" and h[7] == x
                       and h[0] <= dep.span[0] < dep.span[1] <= h[1])
            if (not leg or b.source(n) != "match " + name or b.d.source[leg[11]:leg[12]] != b"true"
                    or not resolved_use(b, l, [x + len("match "), y], True)):
                return
            lanes.append(str(leg[5]) + "." + str(leg[6]))
        else:
            failure = only(h for h in b.d.hir["failure"] if h[4] == b.owner and h[10:12] == (x, y)
                           and h[0] <= dep.span[0] < dep.span[1] <= h[1])
            if not failure or b.source(n) != "true":
                return
            rhs = only(h for h in b.d.hir["initializer"] if h[4:] == failure[4:])
            if not rhs or not resolved_use(b, l, list(rhs[:2]), True):
                return
            lanes.append(str(failure[5]) + ".0")
        labels.append(name + " is " + str(value).lower())
        via.append(n)
    return "When " + " and ".join(labels) + ", ", via, "/".join(lanes)


def path(b, i, dep):
    e = b.events[i]
    w = only(b.peers(dep.write, WRITERS, dict(local=0, projection=[])))
    x, y = dep.span
    if (w is None or b.site(w)["macros"] or b.site(w)["span"] != b.site(w)["callsite"]
            or not x <= b.site(w)["span"][0] < b.site(w)["span"][1] <= y
            or not only(h for h in b.d.hir["leave"] if h[4] == b.owner and h[:2] == dep.span
                        and h[2] == h[3] == dep.line) or not b.d.source[x:y].startswith(b"return")):
        return
    cases = outcomes(b, dep.write[0])
    if not cases or outcomes(b, e["at"][0]) != cases:
        return
    if direct := parameters(b, dep, cases):
        head, via, lane = direct
        return head, [w, *via], lane
    tests = [checked(b, c) for c in cases]
    if not all(tests):
        return
    if len(tests) == 1 and tests[0][0] != "pass":
        prefix = "When " + tests[0][0]
    elif len(tests) == 2 and tests[0][0] == "pass" and tests[1][0] != "pass":
        prefix = "On each pass where " + tests[1][0]
    else:
        return
    return prefix + ", ", [w, *(n for _, via in tests for n in via)], None


def storage(b, i, d, name):
    """Follow a straight-line close through intervening drops to StorageDead."""
    if name == "this iterator":
        return
    e = b.events[i]
    at = tuple(e["normal"])
    seen = set()
    while at not in seen:
        seen.add(at)
        if routes(b.d, b.raw).origins(at) != {d}:
            return
        end = only(b.peers(at, "ScopeEnd", e["place"]))
        if end is not None:
            if endpoint(b, end) and not b.reasons[end] and written_row(b, end) == written_row(b, i):
                return end
            return
        if list(b.peers(at, WRITERS | READS | {"DropSite"}, e["place"])):
            return
        steps = edges(b, list(at))
        if len(steps) != 1 or b.pred[steps[0]] != {at}:
            return
        at = steps[0]


def titles(b, i, d, head, leg, lexical):
    e = b.events[i]
    l = e["place"]["local"]
    for t in b.participants[l]:
        m = t.m
        if (m.role != "dot" or m.endpoints != (m.handle, None) or m.line != d.line or m.line != m.end
                or not m.hit or not m.binding or b.binding(m, m.handle) != m.binding
                or not (name := subject_name(b, e["place"], m))):
            continue
        if name == "this iterator":
            if (leg or lexical or not head.startswith("On each pass where ") or b.root(l) != "iter"
                    or not b.v[l]["ty"].startswith("std::vec::IntoIter<")
                    or "Desugaring(ForLoop)" not in b.site(i)["lowering"]
                    or (m.binding.start, m.binding.stop) != tuple(b.site(i)["callsite"])):
                continue
        elif not binding(b, m.binding, l) or column(b, l, m) != name:
            continue
        if leg:
            if (m.lane != ("" if lexical and "/" in leg else leg) or not routes(b.d, b.raw).lane(m, d.span)
                    or b.d.stroke_lanes.get(m.id, m.lane) != m.lane):
                continue
        elif not side(b, m) or not check_path(b, i, m, head, d):
            continue

        def context(mark, words, start, width):
            return words[start][0] == head and not any(h for h, _ in words[start+1:start+width])

        if lexical:
            hit = t.match(quote(name + " goes out of scope."), quote(name + " leaves scope."), context=context)
        else:
            hit = whole(b, i, t, name, lambda x, y: t.match(x, y, context=context), False)
        if (agreement(t, hit) == head and all(seq.count(seq[j]) == 1
                                              for seq, (j, _) in zip(t.words, hit[1:], strict=True))):
            yield hit, name


def leaving(b, i, d):
    e = b.events[i]
    p = e["place"]
    lexical = e["k"] == "ScopeEnd"
    if (d.residual or b.site(i)["macros"] or p["projection"] or not b.root(p["local"]) or written_row(b, i) == d.line
            or not (proof := path(b, i, d))):
        return
    head, via, leg = proof
    if lexical:
        if not leg or not endpoint(b, i):
            return
        keys = [i]
    else:
        graph = {r["bb"]: r for r in b.raw["runtime_graph"]}
        data = retained(b, i, graph)
        if (not data or data[0] != "whole" or not e["drop_live"] or e["glue_paths"] != [p]
                or e["initialized"] != [p] or e["absent"] or e["drop_origins"]
                or not b.v[p["local"]]["needs_drop"] or not e["normal"] or not b.blocks[e["at"][0]]["real"]
                or b.blocks[e["at"][0]]["end"] != e["at"] or b.blocks[e["at"][0]]["cleanup"]
                or b.events[data[1][0]]["fields"] or b.events[data[1][0]]["at"] != e["at"]
                or edges(b, e["at"]) != [tuple(e["normal"])]):
            return
        keys = [i, *data[1]]
    result = only(titles(b, i, d, head, leg, lexical))
    if result:
        hit, label = result
        if not lexical and (end := storage(b, i, d, label)) is not None:
            keys.append(end)
        reason = "matched parameter return" if leg else "return on a side stroke"
        b.record(keys, [hit], reason, via=via, rows={d.line: "checked return"})


def box(b, i):
    e = b.events[i]
    p = e["place"]
    cases = outcomes(b, e["at"][0])
    if not (len(cases) == (2 if e["replace"] else 1) and all(c[0] == "bool" for c in cases)):
        return
    via = allocation(b, i)
    if via is None:
        return
    tests = [checked(b, c) for c in cases]
    if not all(tests) or not e["replace"] and tests[0][0] != "the Boolean constant tests false":
        return
    head = "When " + " and ".join(name for name, _ in tests) + ", "
    if e["replace"]:
        a, = via
        op = written(b, a)
        if (not op or op[-1] != "assign" or list(op[6:8]) != b.site(i)["span"]
                or b.events[a]["type"] != b.v[p["local"]]["ty"] or not b.events[a]["repr"]["glue"]
                or only(j for j in b.kind["DropSite"] if b.events[j]["place"] == p and b.events[j]["replace"]
                        and written_row(b, j) == written_row(b, i)) != i):
            return
    found = []
    for t in b.participants[p["local"]]:
        m = t.m
        if (m.role != "dot" or m.endpoints != (m.handle, None) or m.end != m.line or not on_site(b, i, m)
                or not binding(b, m.binding, p["local"]) or not (name := column(b, p["local"], m))
                or not check_path(b, i, m, head)):
            continue
        if e["replace"]:
            old = quote("the old value in " + name)
            hit = t.match("Rust runs the Box destructor for " + old + r"\.",
                          "box destructor for " + old + r" runs\.")
        else:
            hit = receipt(b, i, t, name, None)
        if (agreement(t, hit) == head and all(seq.count(seq[j]) == 1
                                               for seq, (j, _) in zip(t.words, hit[1:], strict=True))):
            found.append(hit)
    if hit := only(found):
        b.record([i], [hit], "Box destructor on a checked Boolean leg",
                 via=[*via, *(j for _, more in tests for j in more)])


def run(b):
    for i in b.kind["DropSite"] + b.kind["ScopeEnd"]:
        if b.reasons[i] or b.rows[i]["rule"]:
            continue
        e = b.events[i]
        deps = routes(b.d, b.raw).origins(e["at"])
        if len(deps) != 1:
            continue
        d, = deps
        if d:
            leaving(b, i, d)
        elif e["k"] == "DropSite" and b.v[e["place"]["local"]]["ty"].startswith("std::boxed::Box<"):
            box(b, i)
