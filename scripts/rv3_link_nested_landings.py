"""An assigned place receives a nested tuple field from either branch.

Both writes to the outer tuple must reach the same read. Follow that
projection separately in each tuple. A statement about one field does
not prove construction or movement of either enclosing tuple.
"""
from rv3_link_arm_fields import distinct
from rv3_link_branch_products import condition, record
from rv3_link_destructure import alternatives, deliveries, landing, packet, staging
from rv3_link_prepared_refs import anchored
from rv3_link_tuple_paths import fields
from rv3_link_updates import dot
from rv3_link_yielded_fields import origin
from rv3_literals import written
from rv3_observe import only
from rv3_paths import outcomes


def leaf(b, goal, ends, q, dst, name):
    path = fields(b, q, goal.read)
    if not path or len(path) != 2 or any(x not in ("0", "1") for x in path):
        return
    data = origin(b, q, path)
    if not data:
        return
    route, (_, src, label, cue, loss), via = data
    inner = written(b, via[-1])
    if (not inner or not cue or cue == "On this path, " or label == name
            or not all(dot(b, i, src.m) and condition(b, i, src.m, cue)
                       and condition(b, i, dst.m, cue) for i in (*via, *route))):
        return
    proof = staging(b, inner, int(path[1]), goal, ends, dst, name, conditional=True)
    if not proof or proof[0] != list(route) or proof[1][0] != loss:
        return
    # One loss followed immediately by one preparation. An additional
    # non-Copy explanation is possible on an exit-path move.
    ready = proof[1][1]
    tails = ("This String value isn’t Copy.", f"{label} has a non-Copy type.")
    for seq, first, second, extra in zip(src.words, loss[1:], ready[1:], tails, strict=True):
        if first[0] or sum(first) != second[0]:
            return
        tail = seq[sum(second):]
        if tail and (tail != [("", extra)] or b.events[goal.read]["type"] != "std::string::String"):
            return
    # The selected writer, not just the source and its name, must be
    # specific to one side of the same switch as the other writer.
    case = only(outcomes(b, b.events[q.event]["at"][0]))
    if case and case[0] == "bool" and all(
            only(outcomes(b, b.events[i]["at"][0])) == case for i in (*route, *via)):
        return case, cue, route, proof[1], via


def incoming(b, g, ends, t, name):
    e = b.events[g.read]
    l = e["place"]["local"]
    source = b.v[l]["source"]
    starts = b.defs[l]
    if (len(starts) != 2 or not b.scratch(l) or source["macros"]
            or not source["span"] == source["callsite"] == list(g.initializer[:2])
            or not alternatives(b, l, g.read, starts)
            or not dot(b, g.final, t.m) or not anchored(b, t.m)
            or t.m.symbols[0].partition("@")[0] != name
            or tuple(b.site(g.final)["span"]) not in b.d.tokens[t.m.handle]):
        return
    paths = []
    for i in starts:
        q = packet(b, i)
        x, y = b.site(i)["span"]
        if (not q or b.events[i]["op"] != "Aggregate" or b.events[i]["fields"]
                or not g.initializer[0] < x < y < g.initializer[1]
                or b.site(i)["callsite"] != [x, y]):
            return
        part = leaf(b, g, ends, q, t, name)
        if not part:
            return
        paths.append(part)
    (a, left, r, u, p), (z, right, s, v, w) = paths
    if (a[2] != z[2] or a[1] == z[1] or a[3] == z[3] or left == right or u[0][0] == v[0][0]
            or any(len(seq) != 2 for seq in t.words)
            or not distinct(u + v) or len(set((*r, *s, *p, *w))) != 12
            or condition(b, w[0], t.m, left) or condition(b, p[0], t.m, right)):
        return
    return [*r, *s, *g.steps], u + v, p + w


def nested_landings(b):
    ends = [g for a in b.kind["Assignment"] if (g := landing(b, a))]
    for g in ends:
        if len(b.events[g.read]["fields"]) != 2 or b.events[g.final]["place"]["projection"]:
            continue
        proof = only(p for t, name in deliveries(b, g) if (p := incoming(b, g, ends, t, name)))
        if proof:
            ids, refs, via = proof
            record(b, ids, refs, "nested field delivered through either tuple", via)
