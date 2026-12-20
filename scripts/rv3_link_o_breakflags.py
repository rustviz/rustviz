"""A guarded destructor after two ways to fill the loop result.

At the closing brace the switch no longer dominates either way.
Reconstruct both arrivals up to the decision and match the drop
only on the one that did not move this value. A short-circuiting
break has two writes even though it has just one jump.
"""
from rv3_calls import call
from rv3_contact import column, resolved_use
from rv3_departures import routes
from rv3_link_jumps import arm, destination, identified, normal
from rv3_link_o_breakparts import result
from rv3_link_o_joinflags import choices
from rv3_link_o_projections import binding
from rv3_link_o_returnflags import flagged
from rv3_link_o_tempends import checked
from rv3_observe import READS, only
from rv3_paths import outcomes
from rv3_transfers import noncopy


def states(b, e, switch, branches, live):
    """Two linear arms. Demand the whole predecessor cut, including
    every suffix after the paths rejoin at an earlier destructor.
    """
    histories = {}
    for side, first in enumerate(branches):
        path = [switch, first]
        while path[-1] != e["at"][0]:
            k = path[-1]
            dest = only(normal(b, k))
            if not checked(b, k) or not dest or dest[1] or dest[0] in path:
                return False
            path.append(dest[0])
        for j in range(len(path)-1):
            histories.setdefault(tuple(path[j:]), set()).add(side == live)
    return consistent(b, e, histories)


def consistent(b, e, histories):
    """Compare each suffix join and account for every predecessor."""
    actual = {tuple(a["via"]): a for a in e["arrivals"]}
    if len(actual) != len(e["arrivals"]) or actual.keys() != histories.keys():
        return False
    for path, states in histories.items():
        a = actual[path]
        if (a["parts"] or a["root"] != (True in states) or a["any"] != a["root"]
                or a["absent"] != (False in states) or a["whole"] != (states == {True})):
            return False
        nxt = path[1:]
        incoming = {tuple(b.blocks[p[0]]["end"]) for p in histories if p[1:] == nxt}
        if b.pred.get((nxt[0], 0)) != incoming:
            return False
    return True


def paired(b, jumps, writes, move):
    legs = [arm(b, jp) for jp in jumps]
    if not all(legs):
        return
    (left, yes), (right, no) = legs
    if (not left.endswith(".0") or right != left[:-1] + "1" or (yes[-1], no[-1]) != ("if", "else")
            or yes[4:12] != no[4:12] or yes[4:8] not in b.d.hir["if"]
            or not yes[4] < yes[8] < yes[9] < yes[0] < yes[1] < no[0] < no[1] == yes[5]):
        return
    ordered, reads = [], []
    for jp, (lane, leg) in zip(jumps, legs, strict=True):
        w = only(w for w in writes if b.site(w)["span"][1] == jp[1])
        if (w is None or not only(h for h in b.d.hir["leg"] if h[4] == b.owner
                                and f"{h[5]}.{h[6]}" == lane and h[:4] + h[7:] == leg)):
            return
        src = only(b.peers(b.events[w]["at"], READS))
        if (src is None or result(b, w, src) != [w, src] or b.events[w]["op"] != "Use"
                or not b.events[src]["move_out"] or b.events[src]["place"]["projection"]
                or not resolved_use(b, b.events[src]["place"]["local"], b.site(src)["span"], True)
                or b.d.source[jp[0]:b.site(w)["span"][0]].split() != [b"break"]):
            return
        ordered.append(w)
        reads.append(src)
    if len(set(ordered)) == 2 and reads.count(move) == 1:
        live = 1 - reads.index(move)
        return ordered, yes[8:12], live, legs[live][0], reads, None


def short(b, jp, writes, move):
    op = only(h for h in b.d.hir["operation"] if h[4] == b.owner and h[-1] == "binary"
              and jp[0] < h[0] < h[1] == jp[1])
    if (not op or arm(b, jp) or op[6] != op[0] or op[11] != op[1]
            or b.d.source[jp[0]:op[0]].split() != [b"break"]
            or b.d.source[op[7]:op[10]].strip() != b"||"):
        return
    w = only(j for j in writes if b.events[j]["k"] == "Assignment")
    f = only(j for j in writes if b.events[j]["k"] == "CallResult")
    if w is None or f is None:
        return
    yes = b.events[w]
    c = call(b, f)
    if (not c or not c.written or c.written[-1] != "call" or c.written[:4] != op[10:14]
            or c.target() != c.function or c.written_position(1) != (1, 1) or set(c.args) != {1}
            or yes["op"] != "Use" or not yes["constant"] or yes["bool"] is not True
            or yes["successor"] or tuple(b.site(w)["span"]) != op[:2] or yes["type"] != "bool"
            or list(b.peers(yes["at"], READS)) or b.events[f]["type"] != "bool"
            or not c.argument(0) or list(c.argument(0)[:2]) != b.site(move)["span"]):
        return
    sent = c.args[1]
    a = b.definition(sent)
    if (a is not None and noncopy(b.events[sent]) and b.events[sent]["move_out"]
            and b.events[sent]["type"] == b.events[move]["type"] and result(b, a, move) == [a, move]
            and b.events[move]["at"][0] == b.events[f]["at"][0]):
        return [w, f], op[6:10], 0, "", [move, a, sent], c.function


def path(b, n, move, loop, jumps):
    init = only(h for h in b.d.hir["initializer"] if h[4] == b.owner and h[:4] == loop[:4])
    if not init or not jumps or len(jumps) > 2 or jumps[0][2] != jumps[-1][2]:
        return
    for jp in jumps:
        if (jp[7] != "break" or destination(b, n, jp) != loop
                or b.d.hir["exits"].count(jp[:4] + loop[:4]) != 1):
            return
    slot = only(j for j, v in enumerate(b.v) if v["user"] and tuple(v["source"]["span"]) == init[10:12])
    if slot is None or len(b.defs[slot]) != 2:
        return
    writes = b.defs[slot]
    for j in writes:
        e = b.events[j]
        if (e["place"] != dict(local=slot, projection=[]) or b.site(j)["macros"] or b.site(j)["lowering"]
                or b.site(j)["span"] != b.site(j)["callsite"] or e["type"] != b.v[slot]["ty"]):
            return
    data = paired(b, jumps, writes, move) if len(jumps) == 2 else short(b, jumps[0], writes, move)
    if not data:
        return
    ordered, test, live, lane, reads, fn = data
    pair = choices(b, test, ordered)
    if not pair or len(pair) != 2:
        return
    r, j = pair
    k = b.events[r]["at"][0]
    src = only(b.peers(b.events[j]["at"], READS))
    branches = [b.events[w]["at"][0] for w in ordered]
    if (src is None or b.events[j]["op"] != "Use" or b.events[j]["constant"]
            or b.events[r]["k"] != "Move" or not b.events[r]["move_out"]
            or not checked(b, k) or b.site(r) != b.site(src) or b.site(src) != b.site(j)
            or tuple(b.site(src)["span"]) != test[:2] or b.site(src)["macros"] or b.site(src)["lowering"]
            or b.site(src)["span"] != b.site(src)["callsite"] or not b.scratch(b.events[j]["place"]["local"])
            or [outcomes(b, dest) for dest in branches] != [[("bool", v, k, dest, None)]
                                                             for v, dest in zip((True, False), branches, strict=True)]
            or not states(b, b.events[n], k, branches, live)):
        return
    op = b.events[src]
    var = op["place"]["local"]
    if (op["k"] != "Copy" or op["ordinal"] or op["op"] != "Use" or not op["copy_type"] or op["move_out"]
            or op["type"] != "bool" or op["place"]["projection"] or not b.root(var) or b.source(src) != b.root(var)
            or not resolved_use(b, var, b.site(src)["span"], True)):
        return
    return jumps[live], lane, b.root(var), live == 0, fn, [src, *pair, *ordered, *reads]


def receipts(b, l, move, jp, lane, cond, positive, fn):
    for t in b.participants[l]:
        m = t.m
        key = m.binding
        name = b.root(l)
        if (not m.hit or m.role != "dot" or m.line != jp[2] or m.end != m.line or m.lane != lane
                or m.symbols != (name, "") or m.endpoints != (m.handle, None) or column(b, l, m) != name
                or not binding(b, key, l) or not identified(b, l, m)
                or not {(key.start, key.stop), tuple(b.site(move)["span"])} <= b.d.tokens[m.handle]
                or b.d.stroke_lanes.get(m.id, "") != lane or not b.d.on_branch(m)
                or not routes(b.d, b.raw).lane(m, jp[:2])
                or not any(s.handle == m.handle and s.role == "line" and not s.lane
                           and s.line == key.line and s.end == m.line for s, _ in b.d.strokes)
                or lane and not any(s.handle == m.handle and s.role == "branch_line" and s.lane == lane
                                    and s.line <= m.line <= s.end for s, _ in b.d.strokes)):
            continue
        head = f"When {cond} is {str(positive).lower()}, "
        expected = [(head, f"Rust drops {name} here."), (head, f"{name} dropped.")]
        if any(not seq or seq[0] != first for seq, first in zip(t.words, expected, strict=True)):
            continue
        if fn:
            other = f"When {cond} is false, "
            if (t.words[0][1:] != [(other, f"{name}’s resource has moved into {fn}."),
                                   ("", f"You can’t use {name}."), ("", f"This {b.v[l]['ty']} value isn’t Copy.")]
                    or t.words[1][1:] != [(other, f"{name} moved into {fn}."), ("", "Unusable."),
                                          ("", f"{name} has a non-Copy type.")]):
                continue
        elif any(len(seq) != 1 for seq in t.words):
            continue
        yield t.target, [0, 1], [0, 1]


def run(b):
    jumps = [jp for jp in b.d.hir["jump"] if jp[4] == b.owner and jp[-1] == "break"]
    if not jumps:
        return
    graph = None
    for n in b.kind["DropSite"]:
        e = b.events[n]
        l = e["place"]["local"]
        if (b.rows[n]["rule"] or b.reasons[n] or e["replace"] or not e["absent"]
                or not checked(b, e["at"][0]) or outcomes(b, e["at"][0])):
            continue
        if graph is None:
            graph = {g["bb"]: g for g in b.raw["runtime_graph"]}
            if (len(graph) != len(b.raw["runtime_graph"])
                    or any(k not in graph for g in graph.values() for k in g["targets"])):
                return
        runtime = flagged(b, n, graph)
        move = only(j for j in b.users[l] if b.events[j]["k"] == "Move")
        w = only(b.defs[l])
        if (runtime is None or w is None or move is None or not noncopy(b.events[move])
                or not b.events[move]["move_out"] or b.events[move]["type"] != b.v[l]["ty"]
                or e["place"] != b.events[move]["place"] or e["place"] != b.events[w]["place"]
                or b.events[w]["type"] != b.v[l]["ty"] or not b.reaches(w, move)
                or not checked(b, b.events[w]["at"][0]) or b.site(w)["macros"] or b.site(w)["lowering"]
                or b.site(w)["span"] != b.site(w)["callsite"] or not b.events[w]["repr"]["glue"]
                or not only(h for h in b.d.hir["initializer"] if h[4] == b.owner
                            and h[:2] == tuple(b.site(w)["span"]) and h[10:12] == tuple(b.v[l]["source"]["span"]))
                or not resolved_use(b, l, b.site(move)["span"], True)):
            continue
        kept = b.events[runtime]
        if (kept["fields"] or kept["runtime"] != [kept["guard"]["on"], 0]
                or len(graph[kept["guard"]["switch"]]["targets"]) != 2):
            continue
        loop = only(h for h in b.d.hir["cycle"] if h[4] == b.owner and h[1] == b.site(n)["span"][1]
                    and h[0] < b.site(w)["span"][0] < b.site(move)["span"][0] < h[1])
        if not loop:
            continue
        exits = sorted(jp for jp in jumps if jp[6] == loop[5])
        proof = path(b, n, move, loop, exits)
        if proof:
            jp, lane, cond, positive, fn, via = proof
            if not b.reaches(w, via[1]):
                continue
            hit = only(receipts(b, l, move, jp, lane, cond, positive, fn))
            if hit:
                b.record([n, runtime], [hit], "intact on one break value path",
                         via=[w, *via], rows={jp[2]: "break writes the loop result before this flagged drop"})
