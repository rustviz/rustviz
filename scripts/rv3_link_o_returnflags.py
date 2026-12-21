"""A common drop flag after returning from two or more branches.

Read rustc's initialization state at the drop for each incoming path
back to its last write of the return slot. A definite drop needs an
intact value. A mixed arrival needs an explicit conditional caption.
No live departure may go uncited.
"""
import re

from rv3_contact import anchors
from rv3_departures import routes
from rv3_destruction import path_context, whole
from rv3_link_branch_ends import decision
from rv3_link_o_boxonly import contrary
from rv3_link_o_normal import retained
from rv3_link_payloads import agreement
from rv3_observe import READS, WRITERS, only, quote
from rv3_paths import direct_outcome, joint, outcomes


def flagged(b, i, graph):
    """One root, two states and a single guarded whole destructor."""
    e = b.events[i]
    p = e["place"]
    l = p["local"]
    x = b.v[l]
    bb = b.blocks[e["at"][0]]
    if (not x["user"] or not b.root(l) or p["projection"] or not x["needs_drop"] or x["copy_type"]
            or e["replace"] or not e["drop_live"] or not e["tracked"] or not e["glue"]
            or e["initialized"] != [p] or e["absent"] != [p] or e["glue_paths"] != [p]
            or e["drop_origins"] or b.site(i)["macros"] or b.site(i)["lowering"]
            or b.site(i)["span"] != b.site(i)["callsite"] or e["at"] != bb["end"]
            or bb["cleanup"] or not bb["real"] or not e["normal"]
            or [a for a in bb["targets"] if not b.blocks[a[0]]["cleanup"]] != [e["normal"]]):
        return
    proof = retained(b, i, graph)
    if not proof or proof[0] != "flag":
        return
    n, = proof[1]
    run = b.events[n]
    branch = run["guard"]
    node = graph[branch["on"]]
    if (graph[branch["off"]]["cleanup"] or branch["off"] == branch["switch"]
            or [a for a in node["targets"] if not graph[a]["cleanup"]] != [branch["off"]]):
        return
    return n


def states(b, i, rt):
    """Require a complete predecessor cut and consistent suffix joins."""
    e = b.events[i]
    arrivals = {tuple(a["via"]): a for a in e["arrivals"]}
    if not arrivals or len(arrivals) != len(e["arrivals"]):
        return
    result = {}
    todo = [(e["at"][0],)]
    while todo:
        path = todo.pop()
        k = path[0]
        if len(path) > 1:
            fact = arrivals.get(path)
            if not fact or fact["parts"]:
                return
            live, gone = fact["root"], fact["absent"]
            if (not (live or gone) or live != fact["any"] or fact["whole"] != (live and not gone)):
                return
            if rt.stops.get(k):
                dep = rt.sources[k, max(rt.stops[k])]
                status = "mixed" if live and gone else "intact" if live else "empty"
                if not dep or result.setdefault(dep, status) != status:
                    return
                continue
        else:
            live = gone = True
            if rt.stops.get(k):
                return
        prev = rt.prev.get(k)
        if not prev or k in prev or any(a in path for a in prev):
            return
        children = [(a, *path) for a in prev]
        if (any(v not in arrivals for v in children)
                or live != any(arrivals[v]["root"] for v in children)
                or gone != any(arrivals[v]["absent"] for v in children)):
            return
        todo.extend(children)
    if result.keys() == rt.origins(e["at"]) and "intact" in result.values():
        return result


def tag(b, dep, case):
    """A specific literal arm, returning from inside its HIR body."""
    k, to = case[2:4]
    bb = b.blocks[k]
    j = only(b.peers(bb["end"], READS))
    num = only(v for v, block in bb.get("switch", ()) if block == to)
    if (j is None or not num or not num.isdecimal() or to == bb["otherwise"]
            or direct_outcome(b, k, to) != case or b.site(j)["macros"]):
        return
    op = b.events[j]
    p = op["place"]
    l = p["local"]
    if (p != bb["tested"] or p["projection"] or op["op"] != "SwitchInt" or op["ordinal"]
            or not op["copy_type"] or not b.v[l]["arg"] or b.defs[l]
            or not re.fullmatch(r"[iu](?:size|8|16|32|64|128)", op["type"])
            or b.v[l]["ty"] != op["type"]):
        return
    x, y = b.site(j)["span"]
    leg = only(h for (owner, _), h in b.d.legs.items() if owner == b.owner and h[-1] == "match"
               and h[4] <= x < y <= h[8] and h[0] <= dep.span[0] < dep.span[1] <= h[1])
    if leg and b.d.source[leg[8]:leg[9]].decode() == num:
        return j, "In the " + num + " arm, "


def departure(b, dep):
    """Check each return and the compiler decisions selecting it."""
    n = only(b.peers(dep.write, WRITERS, dict(local=0, projection=[])))
    if n is None or b.site(n)["macros"] or contrary(b, n):
        return
    via = [n]
    cases = outcomes(b, dep.write[0])
    if not cases:
        return
    if len(cases) == 1 and cases[0][0] == "test" and not dep.residual:
        arm = tag(b, dep, cases[0])
        if arm:
            return [n, arm[0]], cases
        return
    for c in cases:
        proof = decision(b, *c[2:4])
        if not proof or proof[0] != c:
            return
        via.extend(proof[1])
    if dep.residual:
        bb = b.blocks[dep.write[0]]
        if (b.events[n]["k"] != "CallResult" or bb["lang"] != "FromResidual"
                or bb["callee"] != "std::ops::FromResidual::from_residual"
                or tuple(b.site(n)["callsite"]) != dep.span):
            return
        case = only(c for c in cases if c[:2] == ("variant", "Break")
                    and tuple(b.site(c[4])["callsite"]) == dep.span)
        if not case:
            return
        discr = case[4]
        p = b.events[discr]["input"]
        make = only(b.defs[p["local"]])
        if (p["projection"] or make is None or b.events[make]["place"] != p
                or b.events[make]["k"] != "CallResult" or not b.reaches(make, discr)
                or b.blocks[b.events[make]["at"][0]]["lang"] != "TryBranch"
                or b.blocks[b.events[make]["at"][0]]["callee"] != "std::ops::Try::branch"
                or "Desugaring(QuestionMark)" not in b.site(discr)["lowering"]):
            return
        # A residual needs the same normal successors in both exported
        # graphs. A surviving targets list alone cannot attest to these
        # three real terminators when the checked edges have been lost.
        for block in (b.events[make]["at"][0], case[2], dep.write[0]):
            info = b.blocks[block]
            if not info["targets"] or info.get("checked_targets") != info["targets"]:
                return
        via.append(make)
    return via, cases


def receipt(b, i, dep, cases, mixed):
    for t, label in anchors(b, b.events[i]["place"]["local"]):
        m = t.m
        key = m.binding
        ctx = path_context(b, i, t, dep)
        if (not ctx or ctx[0] != label or m.line != dep.line or m.end != m.line
                or m.endpoints != (m.handle, None) or b.d.stroke_lanes.get(m.id, m.lane) != m.lane
                or b.d.by_definition.get((b.body, key.start, key.stop)) != key
                or not only(h for h in b.d.hir["definition"] if h[4] == b.owner
                            and h[:2] == (key.start, key.stop) and h[-1] == key.name)):
            continue
        name = quote(label)
        if mixed:
            hit = whole(b, i, t, label, lambda a, z: t.match(a, z, context=ctx[1]), True)
        else:
            hit = t.match(name + r"’s (?:resource|value) is dropped when the function returns\.",
                          name + r" dropped on return\.", context=ctx[1])
        header = agreement(t, hit)
        if len(cases) == 1 and cases[0][0] == "test":
            choice = tag(b, dep, cases[0])
            if choice and header == choice[1]:
                yield hit
            continue
        if not header or not header.startswith("When ") or not header.endswith(", "):
            continue
        # A named failure can identify a particular definite drop
        # where a bare question mark would conflate two operands.
        # The receiver must be intact on that departure (proof below).
        # Resolve the switch and its exact operand independently.
        if (not mixed and dep.residual and len(cases) == 1
                and header == "When " + b.d.source[slice(*dep.span)].decode() + " fails, "):
            from rv3_drop_operands import named_returns
            from rv3_question_paths import spelling
            deps = routes(b.d, b.raw).origins(b.events[i]["at"])
            tested = named_returns(b, i, deps, t, label)
            if (tested and tested.span == dep.span
                    and header == f"When {spelling(b, tested)} fails, "):
                yield hit
            continue
        if mixed and dep.residual and header == "When " + b.d.source[slice(*dep.span)].decode() + " fails, ":
            yield hit
            continue
        # A bare question mark does not identify one of two failing
        # evaluations on this row if their drop outcomes differ.
        if dep.residual and header in ("When ? takes the early exit, ", "When ? fails, "):
            if only(h[:2] for h in b.d.hir["question"]
                    if h[4] == b.owner and h[3] == dep.line) != dep.span:
                continue
        terms = header[5:-2].split(" and ")
        if header == "When one ? succeeds and the next fails, ":
            terms = ["? succeeds", "? fails"]
        if len(terms) == len(cases) and joint(b, cases, terms):
            yield hit


def proof(b, i, rt):
    flags = states(b, i, rt)
    if not flags:
        return
    hits = []
    via = []
    rows = {}
    for dep in sorted(flags, key=lambda d: d.write):
        part = departure(b, dep)
        if not part:
            return
        steps, cases = part
        via.extend(steps)
        hits_here = list(receipt(b, i, dep, cases, flags[dep] == "mixed"))
        if flags[dep] != "empty":
            hit = only(hits_here)
            if not hit or hit in hits:
                return
            hits.append(hit)
            rows[dep.line] = "return on this departure"
        elif hits_here:
            return
    return hits, rows, list(dict.fromkeys(via))


def run(b):
    graph = None
    for i in b.kind["DropSite"]:
        if b.rows[i]["rule"] or b.reasons[i]:
            continue
        e = b.events[i]
        rt = routes(b.d, b.raw)
        exits = rt.origins(e["at"])
        if len(exits) < 2 or None in exits:
            continue
        if graph is None:
            graph = {x["bb"]: x for x in b.raw["runtime_graph"]}
            if (len(graph) != len(b.raw["runtime_graph"])
                    or any(k not in graph for x in graph.values() for k in x["targets"])):
                return
        n = flagged(b, i, graph)
        if n is not None and (result := proof(b, i, rt)):
            hits, rows, via = result
            # A named failure is offered only for a whole local on
            # this dot. Neither style may contradict the other receipt.
            if any(re.fullmatch(r"When .+\? fails, ", agreement(b.by_target[h[0]], h) or "")
                   for h in hits):
                from rv3_drop_operands import complete, whole_runtime
                if (not whole_runtime(b, n, graph)
                        or not all(complete(b.by_target[h[0]], hits) for h in hits)):
                    continue
            b.record([i, n], hits, "drop flag resolved for each return", rows=rows, via=via)
