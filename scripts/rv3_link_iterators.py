"""An anonymous iterator with more than one normal exit.

Recover every incoming edge, including the break inserted by rustc for
None. An unbound column can be resolved only if the complete set of
visible notices matches one such iterator and no other column does.
"""
from collections import defaultdict
from dataclasses import dataclass

from rv3_borrows import erased
from rv3_calls import call
from rv3_contact import qualifier, resolved_use
from rv3_departures import routes
from rv3_destruction import single_runtime
from rv3_inventory import loc
from rv3_link_jumps import arm, decisions, route
from rv3_observe import Body, WRITERS, only
from rv3_paths import check_path, loop_result, outcomes
from rv3_readback import Binding
from rv3_transfers import noncopy, using


@dataclass
class Iterator:
    local: int
    loop: tuple
    into: int
    next_call: int
    via: list


@dataclass
class Exit:
    witness: int
    span: tuple
    kind: str
    lane: str = ""


def issuance(b, n):
    e = b.events[n]
    storage = e["store"]
    if (e["kind"] not in ("Mut { kind: Default }", "Mut { kind: TwoPhaseBorrow }")
            or storage["projection"] or not b.scratch(storage["local"])
            or not only(q for q in b.raw["loans"] if all(q[k] == e[k]
                        for k in ("loan", "at", "kind", "place", "store")))):
        return
    w = only(b.defs[storage["local"]])
    if w is not None and b.events[w]["at"] == e["at"] and b.events[w]["place"] == storage:
        if b.events[w]["op"] == "Ref" and b.events[w]["auto_ref"]:
            return w


def moved_iterator(b, result, moved, written):
    """A direct Use can give the receiving local fresh region variables."""
    call_result, read, store = (b.events[i] for i in (result, moved, written))
    src, dst = call_result["place"], store["place"]
    if (src["projection"] or dst["projection"] or src == dst or read["place"] != src
            or not b.scratch(src["local"]) or only(b.defs[src["local"]]) != result
            or not b.reaches(result, moved) or read["type"] != call_result["type"]
            or read["repr"] != call_result["repr"] or read["repr"] != store["repr"]):
        return False
    a, z = b.v[src["local"]], b.v[dst["local"]]
    return (not a["copy_type"] and not z["copy_type"] and a["needs_drop"] and z["needs_drop"]
            and a["ty"] == z["ty"] == erased(read["type"]) == erased(store["type"]))


def iterator(b, l):
    """From IntoIterator's result, through the actual receiver of next."""
    slot = dict(local=l, projection=[])
    w = only(b.defs[l])
    if w is None or b.events[w]["place"] != slot:
        return
    moved = using(b, w)
    if moved is None or not noncopy(b.events[moved]):
        return
    j = b.definition(moved)
    c = call(b, j) if j is not None else None
    if (not c or c.result != j or c.block.get("lang") != "IntoIterator"
            or c.block["callee"] != "std::iter::IntoIterator::into_iter" or set(c.args) != {1}
            or (b.events[j]["type"] != b.events[w]["type"] and not moved_iterator(b, j, moved, w))):
        return
    loop = only(r for r in b.d.hir["cycle"] if r[4] == b.owner and r[:2] == tuple(c.site["callsite"]))
    if not loop or b.v[l]["source"]["callsite"] != c.site["callsite"]:
        return
    bor = only(i for i in b.users[l] if b.events[i]["k"] == "Borrow" and b.events[i]["place"] == slot)
    if bor is None or (ref := issuance(b, bor)) is None:
        return
    inner = dict(local=b.events[ref]["place"]["local"], projection=["deref"])
    res = only(i for i in b.kind["Reservation"] if b.events[i]["place"] == inner)
    if res is None or (receiver := issuance(b, res)) is None or not b.reaches(ref, res):
        return
    handle = b.events[receiver]["place"]
    arg = only(i for i in b.users[handle["local"]] if b.events[i]["k"] == "Move"
               and b.events[i]["place"] == handle and b.events[i]["op"] == "Call")
    if arg is None or b.definition(arg) != receiver:
        return
    next_call = call(b, arg)
    if (not next_call or next_call.block.get("lang") != "IteratorNext"
            or next_call.block["callee"] != "std::iter::Iterator::next"
            or next_call.args != {1: arg} or not any(
                loan["loan"] == b.events[res]["loan"] and
                loan.get("activate") == b.events[next_call.result]["at"] for loan in b.raw["loans"])):
        return
    via = [j, moved, w, bor, ref, res, receiver, arg, next_call.result]
    if any(b.site(i)["lowering"] != ["Desugaring(ForLoop)"] or b.site(i)["macros"]
           or tuple(b.site(i)["callsite"]) != loop[:2] for i in via):
        return
    return Iterator(l, loop, j, next_call.result, via)


def arrivals(b, n, it):
    """Cut at the first reaching write on every normal predecessor."""
    loop = it.loop
    work = [tuple(b.events[n]["at"])]
    seen = set()
    values = set()
    found = {}
    while work:
        k, end = work.pop()
        bb = b.blocks[k]
        if k in seen or not bb["real"] or bb["cleanup"]:
            return
        seen.add(k)
        prior = next((j for p in reversed(range(end)) for j in b.peers([k, p], WRITERS)), None)
        if prior is None:
            if not k or not b.pred.get((k, 0)):
                return
            for parent, pos in b.pred[k, 0]:
                pred = b.blocks[parent]
                if (k in pred.get("invalid", ()) or
                        [p for p in pred["targets"] if not b.blocks[p[0]]["cleanup"]] != [[k, 0]]):
                    return
                work.append((parent, pos+1))
            continue
        op = b.events[prior]
        s = b.site(prior)
        if (op["k"] != "Assignment" or op["op"] != "Use" or not op["constant"] or not op["unit"]
                or op["place"]["projection"] or s["macros"] or s["span"] != s["callsite"]):
            return
        values.add(op["place"]["local"])
        jp = only(r for r in b.d.hir["jump"] if r[4] == b.owner and r[6:] == (loop[5], "break")
                  and r[:2] == tuple(s["span"]))
        if not jp:
            return
        implicit = jp[:2] == loop[:2]
        if implicit:
            if s["lowering"] != ["Desugaring(ForLoop)"]:
                return
        elif (s["lowering"] or not loop[0] < jp[0] < jp[1] < loop[1] or jp[2] != jp[3]
              or not b.d.source[jp[0]:jp[1]].startswith(b"break")):
            return
        leg = only(case for case in outcomes(b, k) if loop_result(b, case) == it.next_call)
        if not leg or leg[1] != ("None" if implicit else "Some"):
            return
        row = loop[3] if implicit else jp[2]
        if row in found:
            return
        found[row] = Exit(prior, jp[:2], "exhaustion" if implicit else "break")
    if len(values) == 1 and loop[3] in found and found[loop[3]].kind == "exhaustion":
        return found


def question(b, cases, loop):
    """A selected Break here is the Try residual, not a loop break."""
    for case in cases:
        if case[:2] != ("variant", "Break"):
            continue
        disc = case[4]
        p = b.events[disc]["input"]
        if not p or p["projection"]:
            continue
        j = only(b.defs[p["local"]])
        c = call(b, j) if j is not None else None
        if (not c or c.result != j or b.events[j]["place"] != p or not b.reaches(j, disc)
                or c.block.get("lang") != "TryBranch" or c.block["callee"] != "std::ops::Try::branch"
                or b.site(disc) != c.site or c.site["macros"]
                or c.site["lowering"] != ["Desugaring(QuestionMark)"]):
            continue
        x, y = c.site["span"]
        if not loop[0] < x < y < loop[1] or b.d.source[y-1:y] != b"?":
            continue
        q = only(r for r in b.d.hir["question"] if r[4] == b.owner and r[:2] == (x, y))
        leg = only(r for r in b.d.hir["lowered"] if r[4] == b.owner and r[7:9] == (x, y)
                   and r[-2:] == ("question", "Break"))
        if q and leg and q[2] == q[3]:
            yield q[2], Exit(disc, (x, y), "residual", f"{leg[5]}.{leg[6]}")


def leaving(b, n, it):
    """A different static drop reached after obtaining an item."""
    e = b.events[n]
    cases = outcomes(b, e["at"][0])
    item = only(case for case in cases if loop_result(b, case) == it.next_call)
    if not item or item[1] != "Some":
        return
    jump = only(route(b, n, b.d.hir["jump"]))
    if jump:
        jp, outer, _ = jump
        if outer[0] < it.loop[0] and it.loop[1] < outer[1]:
            info = arm(b, jp)
            lane = info[0] if info and decisions(b, n, jp) else ""
            return {jp[2]: Exit(n, jp[:2], jp[-1], lane)}
        return
    departure = only(routes(b.d, b.raw).origins(e["at"]))
    if departure and not departure.residual:
        w = only(b.peers(departure.write, WRITERS, dict(local=0, projection=[])))
        x, y = departure.span
        if w is not None and it.loop[0] < x < y < it.loop[1] and b.d.source[x:y].startswith(b"return"):
            return {departure.line: Exit(w, (x, y), "return")}
    failure = only(question(b, cases, it.loop))
    if failure:
        return dict([failure])


def sites(b, it):
    """Account for every live normal site, exactly once per exit row."""
    result = {}
    rows = set()
    for n in b.users[it.local]:
        e = b.events[n]
        if e["k"] != "DropSite":
            continue
        if (b.rows[n]["rule"] or not e["drop_live"] or e["place"]["projection"]
                or b.site(n)["macros"] or tuple(b.site(n)["callsite"]) != it.loop[:2]
                or b.site(n)["span"] != [it.loop[1]-1, it.loop[1]]):
            return
        runtime = single_runtime(b, n)
        if runtime is None or b.rows[runtime]["rule"]:
            return
        paths = arrivals(b, n, it) or leaving(b, n, it)
        if not paths or rows.intersection(paths):
            return
        result[n] = runtime, paths
        rows.update(paths)
    if len(rows) > 1 and it.loop[3] in rows:
        return result


def read(b, it, ends, dots):
    """One acquisition, and a separate, correctly guarded dot per exit."""
    paths = {row: arrival for _, group in ends.values() for row, arrival in group.items()}
    if (len(dots) != 1 + len(paths) or {t.m.line for t in dots} != {it.loop[2], *paths}
            or it.loop[2] in paths):
        return
    start = only(t for t in dots if t.m.line == it.loop[2])
    rt = routes(b.d, b.d.bodies[b.owner])
    if not start or not rt.lane(start.m, it.loop[:2]):
        return
    intake = start.match(r"[Tt]he loop gets its items from this iterator\.",
                         r"[Tt]he loop receives its iterator\.", context=qualifier(b, it.into))
    if not intake or start.words[0][intake[1][0]][0] != start.words[1][intake[2][0]][0]:
        return
    refs = {}
    for row, exit in sorted(paths.items()):
        t = only(t for t in dots if t.m.line == row)
        if not t or not rt.lane(t.m, exit.span):
            return

        def selected(m, seq, pos, size):
            cue = seq[pos][0]
            if exit.kind != "exhaustion" and not cue:
                return False
            if (exit.kind == "residual" or cue == "On this path, ") and (
                    not exit.lane or exit.lane not in m.lane.split("/")):
                return False
            # A residual is selected by the edge, not the switch itself.
            witness = next(n for n, (_, group) in ends.items() if row in group)
            return check_path(b, witness if exit.kind == "residual" else exit.witness, m, cue)

        hit = t.match(r"Rust drops this iterator here\.", r"[Tt]his iterator dropped\.", context=selected)
        # The closing dot can name both routes when the implicit
        # None and a written break reach the very same DropSite and
        # its single runtime drop. Still require every other exit dot.
        if (not hit and row == it.loop[3] and exit.kind == "exhaustion"
                and any(row in group and any(p.kind == "break" for p in group.values())
                        for _, group in ends.values())):
            hit = t.match(r"Rust drops this iterator once, on early exit or when next\(\) returns None\.",
                          r"One iterator drop on early exit or when next\(\) returns None\.",
                          context=lambda m, seq, pos, size: not seq[pos][0] and selected(m, seq, pos, size))
        if not hit or t.words[0][hit[1][0]][0] != t.words[1][hit[2][0]][0]:
            return
        refs[row] = hit
    return intake, refs


def resolve(d, targets):
    """Check columns with exits outside the ordinary attachment rows.

    Determine the required rows independently of the text. Losing a
    jump dot must not make an iterator eligible for a shorter proof at
    the closing brace alone.
    """
    d.joined_iterators = {}
    if not d.iterators:
        return
    bodies = {}
    required = {}
    for owner, l in sorted(d.iterators):
        if owner not in bodies:
            bodies[owner] = Body(d, d.bodies[owner], targets)
        b = bodies[owner]
        it = iterator(b, l)
        if not it or not (ends := sites(b, it)):
            continue
        rt = routes(d, b.raw)
        if any(set(paths) - rt.end_rows(b.events[n]) - rt.breaking(b.events[n])
               for n, (_, paths) in ends.items()):
            required[owner, l] = it, ends
    if not required:
        return
    for h, key in list(d.temp_bindings.items()):
        if (key.body, key.local) in required:
            del d.temp_bindings[h]
    columns = defaultdict(list)
    for t in targets:
        h = t.m.handle
        if (t.m.role == "dot" and h not in d.chosen and h not in d.temp_bindings
                and d.columns.get(h, "").startswith("(temporary")):
            columns[h].append(t)
    certs = defaultdict(list)
    for (owner, l), (it, ends) in required.items():
        b = bodies[owner]
        for h, dots in columns.items():
            if d.temp_options.get(h) and d.temp_options[h] != {(owner, l)}:
                continue
            if any(t.m.binding or t.m.column != d.columns[h] or t.m.endpoints != (h, None)
                   or t.m.end != t.m.line for t in dots):
                continue
            refs = read(b, it, ends, dots)
            if refs:
                certs[h].append((owner, it, ends, *refs))
    for h, choices in certs.items():
        if len(choices) != 1:
            continue
        owner, it, *_ = choices[0]
        if any(o == owner and x.local == it.local for g, others in certs.items()
               if h != g for o, x, *_ in others):
            continue
        key = Binding(owner, it.local, d.columns[h], *it.loop[:3])
        d.temp_bindings[h] = key
        d.joined_iterators[h] = choices[0]


def merged(b):
    from rv3_link_next_returns import next_returns
    next_returns(b)
    for owner, it, ends, intake, refs in getattr(b.d, "joined_iterators", {}).values():
        if owner != b.body:
            continue
        for n, (runtime, paths) in ends.items():
            via = it.via + [p.witness for p in paths.values() if p.witness != n]
            rows = {row: "written loop exit" for row in paths}
            why = " and ".join(p.kind for p in paths.values())
            b.record([n, runtime], [intake, *(refs[r] for r in paths)], "iterator drop on " + why,
                     via=via, rows=rows)


def input_move(b, c, read, stage, arg, arrow, hit, effect):
    """The arrow must point to this call's iterator, even in nested loops."""
    from rv3_link_payloads import agreement
    m = arrow.m
    owner, it, _, intake, _ = b.d.joined_iterators[m.endpoints[1]]
    source = b.events[read]
    l = source["place"]["local"]
    span = b.site(read)["span"]
    key = b.binding(m, m.endpoints[0])
    tokens = b.d.tokens[m.endpoints[0]]
    if not key or (key.body, key.local) != (b.body, l):
        return
    if tuple(span) not in tokens:
        # A sole resolved use in the body can be unlinked in the code
        # panel. Require both the exact definition token on the arrow
        # column and the unique HIR reference that fed IntoIterator.
        use = only(r for r in b.d.hir["use"] if r[4:7] == (b.owner, key.start, key.stop))
        if not use or use[:2] != tuple(span) or (key.start, key.stop) not in tokens:
            return
    if (owner != b.body or it.into != c.result or c.args != {1: arg}
            or source["place"]["projection"] or source["type"] != b.events[arg]["type"]
            or source["type"] != b.events[stage]["type"] or source["type"] != b.v[l]["ty"]
            or b.v[l]["copy_type"] or b.v[b.events[stage]["place"]["local"]]["copy_type"]
            or c.block["arguments"] != [b.site(read)] or not resolved_use(b, l, span, True)
            or b.site(read)["macros"] or b.site(read)["lowering"]
            or not it.loop[0] < span[0] < span[1] < it.loop[1]
            or m.line != m.end or b.by_target[intake[0]].m.line != m.line):
        return
    cue = agreement(arrow, hit)
    dot = b.by_target[effect[0]]
    if (cue is None or cue != agreement(dot, effect) or cue != agreement(b.by_target[intake[0]], intake)
            or dot.m.handle != m.endpoints[0] or dot.m.endpoints != (dot.m.handle, None)
            or dot.m.end != m.line):
        return
    if dot.m.lane != m.lane:
        # Some arrows and iterator columns run in the trunk while the
        # source dot remains inside the enclosing if. Prove that arm
        # from its own tested span and the edge reaching IntoIterator.
        leg = b.d.legs.get((b.owner, dot.m.lane))
        if (m.lane or not cue or not leg or leg[-1] != "if"
                or not leg[0] <= it.loop[0] < it.loop[1] <= leg[1]
                or not any(kind == "bool" and val and
                           tuple(b.sites[loc(b.blocks[k]["end"])]["span"]) == leg[8:10]
                           for kind, val, k, *_ in outcomes(b, source["at"][0]))):
            return
    b.record([read, stage, arg], [hit, effect, intake], "move into this loop's iterator",
             via=it.via)
