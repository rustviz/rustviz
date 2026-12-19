"""A let reference extends a temporary to a choice of block exits.

The creating dot belongs to the temporary, not the holder. Require
the latter's declaration and the former's receipt, the real temporary
destructor and the exact slot death reached on that exit.
"""
from typing import NamedTuple

from rv3_borrows import erased, issue_store
from rv3_boundaries import edges
from rv3_contact import anchors, resolved_use
from rv3_jump_ends import backedge
from rv3_link_branch_ends import decision
from rv3_link_exits import previous_break
from rv3_link_index_receivers import same_loan
from rv3_link_initializers import destination
from rv3_link_jumps import destination as jumps_to
from rv3_link_o_calltemps import fresh
from rv3_link_o_tempends import checked, closing, maker, match_legs, receipt, whole
from rv3_link_o_tempholders import source
from rv3_link_parameter_patterns import binding
from rv3_link_patterns import path_to
from rv3_observe import LEND, only, quote
from rv3_paths import check_path, outcomes, written_row
from rv3_transfers import payload, using


class Extension(NamedTuple):
    issue: int
    reference: int
    value: int
    handle: str
    first: tuple
    head: str


def lent(b, w, j):
    """This exact immutable reference, on the same temporary axis."""
    q = b.events[j]
    p = q["place"]
    l = q["store"]["local"]
    a = issue_store(b, j)
    if (p != b.events[w]["place"] or q["k"] != "Borrow" or q["kind"] != "Shared" or q["fields"]
            or q["loan"] is None or not same_loan(b, q) or only(b.peers(q["at"], LEND)) != j
            or a is None or only(b.defs[l]) != a or b.events[a]["auto_ref"] or b.definition(j) != w
            or not path_to(b, w, j) or not b.v[l]["immutable_ref"] or b.v[l]["arg"]):
        return
    name = b.root(l)
    key = binding(b, l, b.v[l]["source"])
    if not name or not key or len([k for k in range(len(b.v)) if b.root(k) == name]) != 1:
        return
    made = b.events[w]
    first = None
    if made["k"] == "CallResult":
        info = fresh(b, j)
        c = maker(b, w)
        if (not info or info[1:3] != ("", a) or not c or info[0].result != w
                or not (first := receipt(b, c)) or first[2] != "On each pass, "
                or b.by_target[first[1][0]].m.lane):
            return
        decl = info[3]
        title = c.target() + "’s result"
    else:
        origin = source(b, j)
        if (not origin or origin[1] != "a temporary value" or origin[3] != [w, a]
                or made["op"] != "Aggregate" or made["aggregate"]["kind"] != "struct"
                or made["aggregate"]["constants"] != list(range(made["aggregate"]["arity"]))
                or not made["aggregate"]["destructor"] or outcomes(b, made["at"][0])):
            return
        _, title, decl, _ = origin
    h = b.d.hir
    x, y = b.site(w)["span"]
    if (decl[6:] not in h["let"] or decl[10:12] != (key.start, key.stop) or decl[2] != decl[3]
            or not only(v for v in h["address"] if v[4] == b.owner and v[:4] == decl[:4])
            or decl[1] != y or b.d.source[decl[0]:x].strip() != b"&" or not only(
                t for t, label in anchors(b, l) if label == name and t.m.line == decl[2]
                and t.m.role == "dot" and t.m.hit and t.m.binding == key
                and destination(b, l, t, decl))):
        return
    ex = quote(f"{name} receives an immutable reference to {title}.")
    br = quote(f"{title} borrowed for {name} (immutable).")
    candidates = []
    for t in b.lines[decl[2]]:
        m = t.m
        if (not m.hit or m.role != "dot" or not m.handle or m.binding or m.lane or m.end != m.line
                or m.endpoints != (m.handle, None) or b.d.stroke_lanes.get(m.id)
                or not b.d.columns.get(m.handle, "").startswith("(temporary")
                or not (hit := t.match(ex, br)) or hit[1:] != ([0, 1], [0, 1])):
            continue
        head = first[2] if first else ""
        if (all(s[0][0] == head and s.count(s[0]) == 1 for s in t.words)
                and check_path(b, j, m, head)):
            candidates.append((m.handle, hit))
    dot = only(candidates)
    if dot and (not first or first[0] == dot[0]):
        return Extension(j, a, w, dot[0], first[1] if first else dot[1], first[2] if first else "")


def choices(b, w):
    p = b.events[w]["place"]
    if p["projection"] or not b.scratch(p["local"]) or not b.v[p["local"]]["needs_drop"]:
        return
    users = b.users[p["local"]]
    j = only(i for i in users if b.events[i]["k"] != "DropSite")
    sites = [i for i in users if i != j]
    if j is None or b.events[j]["k"] != "Borrow" or len(sites) not in (2, 3):
        return
    origin = lent(b, w, j)
    if not origin:
        return
    l = b.events[j]["store"]["local"]
    prior = outcomes(b, b.events[w]["at"][0])
    branches = {}
    for i in sites:
        e = b.events[i]
        pair = whole(b, i)
        cases = outcomes(b, e["at"][0])
        if (not pair or pair[0] != w or b.site(i) != b.site(sites[0]) or b.source(i) != "}"
                or not cases or cases[:-1] != prior or not path_to(b, w, i, cases[-1])):
            return
        k, target = cases[-1][2:4]
        end = only(u for u in b.users[l] if b.events[u]["k"] == "ScopeEnd"
                   and b.events[u]["at"][0] == e["normal"][0] and path_to(b, i, u))
        if (end is None or b.site(end).get("ends_slot") != l or b.site(end)["span"] != b.site(i)["span"]
                or b.events[end]["place"] != b.events[j]["store"] or target in branches):
            return
        branches[target] = (i, pair[1], end, cases[-1])
    bb = only({case[2] for _, _, _, case in branches.values()})
    if (bb is not None and checked(b, bb)
            and sorted(edges(b, b.blocks[bb]["end"])) == sorted((u, 0) for u in branches)):
        return origin, bb, branches


def departure(b, i, bb, leg, loop, kind):
    jump = only(j for j in b.d.hir["jump"] if j[4] == b.owner and j[-1] == kind
                and leg[0] <= j[0] < j[1] <= leg[1])
    if (not jump or jumps_to(b, i, jump) != loop or jump[2] != jump[3]
            or b.d.source[leg[0]:jump[0]].strip(b" \n\t{") or b.d.source[jump[1]:leg[1]].strip(b" \n\t;}")):
        return
    earlier = previous_break(b, i)
    repeats = backedge(b, b.events[i]["at"], bb, loop[:2])
    if kind == "break":
        if not repeats and earlier and earlier[1] == jump and jump[:4] + loop[:4] in b.d.hir["exits"]:
            return jump[2]
    elif repeats and not earlier:
        return jump[2]


def loop_for(b, origin, cut):
    first = b.site(origin.value)["span"][0]
    stop = b.site(cut)["span"][1]
    return only(u for u in b.d.hir["cycle"] if u[4] == b.owner and u[0] < first < stop == u[1]
                and u[:4] in b.d.hir["loop"] and u[3] == written_row(b, cut))


def conditional(b, _origin, bb, branches, loop):
    result = {}
    for i, _, _, case in branches.values():
        step = decision(b, *case[2:4])
        if case[0] != "bool" or not step or step[0] != case:
            return
        read, test = step[1]
        cond = b.events[test]
        span = tuple(b.site(test)["span"])
        leg = only(h for h in b.d.hir["leg"] if h[4] == b.owner and h[11:13] == span
                   and h[-1] == ("if" if case[1] else "else") and h[7:11] in b.d.hir["if"])
        if (not leg or leg[:4] not in b.d.hir["block"] or b.site(test) != b.site(read)
                or cond["op"] != "Operator" or cond["operator"] != "Eq" or not only(
                    h for h in b.d.hir["operation"] if h[4] == b.owner and h[:2] == span
                    and h[-1] == "binary" and b.d.source[h[7]:h[10]].strip() == b"==")):
            return
        kind = "break" if case[1] else "continue"
        line = departure(b, i, bb, leg, loop, kind)
        if not line:
            return
        text = b.source(test)
        head = text if case[1] else "(" + text + ") is false"
        result[case[3]] = (line, f"{leg[5]}.{leg[6]}" if case[1] else "",
                           "On each pass where " + head + ", ", kind, [test, read])
    return result


def arm_switch(b, origin, bb, branches, loop):
    """A scalar SwitchInt on the shared item copied from Some."""
    block = b.blocks[bb]
    p = block["tested"]
    n = only(b.peers(block["end"], "Copy", p))
    if n is None or p["projection"] != ["deref"] or any(v[-1][0] != "test" for v in branches.values()):
        return
    l = p["local"]
    e = b.events[n]
    a = only(b.defs[l])
    if (e["op"] != "SwitchInt" or not e["copy_type"] or e["ordinal"] or e["fields"]
            or e["type"] not in ("u8", "u16", "u32", "usize") or b.v[l]["ty"] != "&" + e["type"]
            or not b.v[l]["immutable_ref"] or a is None or not b.reaches(a, n)):
        return
    j = using(b, a)
    previous = only(outcomes(b, b.events[origin.value]["at"][0]))
    if j is None or not previous or previous[:2] != ("variant", "Some"):
        return
    part = payload(b, j)
    if (not part or part[0] != previous or part[1] or part[3:] != (0, [])
            or b.events[j]["k"] != "Copy" or erased(b.events[j]["type"]) != b.v[l]["ty"]
            or not checked(b, previous[2]) or not decision(b, *previous[2:4])):
        return
    x, y = b.site(n)["span"]
    h = b.d.hir
    match = only(u for u in h["match"] if u[0] == x and y < u[1] <= loop[1])
    use = only(u for u in h["use"] if u[4] == b.owner and x < u[0] < u[1] == y)
    if (not match or not use or b.d.source[x:use[0]].strip() != b"match"
            or not resolved_use(b, l, list(use[:2]), False)):
        return
    arms = match_legs(b, match)
    if len(arms) != len(branches) or len(block["switch"]) + 1 != len(arms):
        return
    result = {}
    for key, leg in arms:
        text = b.d.source[slice(*leg[8:10])]
        if leg[:4] not in h["arm"] or not text:
            return
        if text == b"_":
            to = block["otherwise"]
            if (to not in branches or b.d.source[leg[0]:leg[1]].strip() != b"{}"
                    or written_row(b, branches[to][0]) != loop[3]):
                return
            line, lane, kind = loop[3], "", "loop body close"
        else:
            if not text.isdigit():
                return
            to = only(u for value, u in block["switch"] if value == text.decode())
            if to not in branches:
                return
            i = branches[to][0]
            kind = b.d.source[leg[0]:leg[1]].decode()
            if kind not in ("break", "continue") or not (line := departure(b, i, bb, leg, loop, kind)):
                return
            lane = key
        if to in result:
            return
        result[to] = (line, lane, "When the " + text.decode() + " arm runs, ", kind, [j, a, n])
    if {v[3] for v in result.values()} == {"loop body close", "break", "continue"}:
        return result


def labelled(b, origin, branches):
    """One break value and one tail, each reaching the return slot."""
    h = b.d.hir
    x = b.site(origin.value)["span"][0]
    stop = b.site(next(iter(branches.values()))[0])["span"][1]
    outer = only(u for u in h["label"] if u[0] < x < u[1] == stop and u in h["block"] and u in h["tail"])
    if not outer:
        return
    label = b.d.source[outer[0]:x].partition(b":")[0]
    if not label.startswith(b"'") or not label[1:].decode().isidentifier():
        return
    result = {}
    for i, _, _, case in branches.values():
        step = decision(b, *case[2:4])
        if case[0] != "bool" or not step or step[0] != case:
            return
        read, test = step[1]
        source_read = using(b, test)
        if source_read is None or b.events[source_read]["k"] != "Copy":
            return
        p = b.events[source_read]["place"]
        cond = b.site(test)["span"]
        leg = only(u for u in h["leg"] if u[4] == b.owner and u[11:13] == tuple(cond)
                   and u[-1] == "if" and u[7:11] in h["if"] and u[:4] in h["block"])
        if (not leg or not b.v[p["local"]]["arg"] or p["projection"]
                or not resolved_use(b, p["local"], cond, False)
                or b.site(test) != b.site(read) or b.site(test) != b.site(source_read)):
            return
        jump = only(u for u in h["jump"] if u[4] == b.owner and u[-1] == "break"
                    and leg[0] < u[0] < u[1] < leg[1] and u[:4] in h["break"])
        value = only(n for n in b.defs[0] if b.events[n]["at"][0] == b.events[i]["at"][0]
                     and b.events[n]["k"] == "Assignment" and path_to(b, n, i))
        if not jump or value is None or b.events[value]["place"]["projection"] or using(b, value) is None:
            return
        span = b.site(value)["span"]
        if case[1]:
            if (not jump[0] < span[0] < span[1] == jump[1] or jump[2] != jump[3]
                    or b.d.source[jump[0]:span[0]].strip() != b"break " + label):
                return
            line, lane, direction = jump[2], f"{leg[5]}.{leg[6]}", "labelled break"
        else:
            if (not leg[1] < span[0] < span[1] < outer[1]
                    or not only(r for r in h["tail"] if r[:2] == tuple(span))):
                return
            line, lane, direction = outer[3], "", "block tail"
        head = "When " + b.source(test) + (" is true, " if case[1] else " is false, ")
        result[case[3]] = (line, lane, head, direction, [source_read, test, read, value])
    return result


def link(b, origin, bb, branches):
    if origin.head:
        first = next(iter(branches.values()))[0]
        loop = loop_for(b, origin, first)
        if not loop:
            return
        reader = conditional if len(branches) == 2 else arm_switch
        points = reader(b, origin, bb, branches, loop)
    elif len(branches) == 2:
        points = labelled(b, origin, branches)
    else:
        return
    if not points or set(branches) != set(points):
        return
    for target, (i, n, end, _) in branches.items():
        line, lane, head, reason, path = points[target]
        if b.rows[i]["rule"] or b.reasons[i]:
            continue
        last = closing(b, i, origin.handle, line, lane, {head})
        if last:
            b.record([i, n], [origin.first, last], "extended temporary destroyed on a distinct block exit",
                     via=[origin.value, origin.issue, origin.reference, *path, end],
                     rows={line: reason}, temporary_drop=origin.value)


def run(b):
    for w in b.kind["CallResult"] + b.kind["Assignment"]:
        p = b.events[w]["place"]
        if (not p["projection"] and b.v[p["local"]]["needs_drop"]
                and only(b.defs[p["local"]]) == w and (plan := choices(b, w))):
            link(b, *plan)
