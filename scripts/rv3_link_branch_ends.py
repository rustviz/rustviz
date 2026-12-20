"""Loan ends selected by one normal edge.

The issue, the outgoing edge and the condition shown on the lender
must agree. A caption that also asserts continuation requires a second,
later exit reached from the opposite edge without renewing the loan.
"""
from collections import defaultdict

from rv3_borrows import edge_matches, issued, issue_store
from rv3_boundaries import edges
from rv3_contact import access_name, anchors, resolved_use
from rv3_end_origins import at_edge, exhaustion, placement, switch
from rv3_observe import READS, only, quote
from rv3_paths import check_path, direct_outcome, exhaustion_prefix, loop_result, outcomes, spelling
from rv3_transfers import using


def decision(b, k, dest):
    """Link a SwitchInt operand to its defining Boolean or discriminant."""
    block = b.blocks[k]
    case = direct_outcome(b, k, dest)
    r = only(b.peers(block["end"], READS))
    if r is None or not case:
        return
    op = b.events[r]
    p = op["place"]
    if (p != block["tested"] or p["projection"] or not op["copy_type"]
            or op["ordinal"] or op["op"] != "SwitchInt"):
        return
    j = only(b.defs[p["local"]])
    if j is None or not b.reaches(j, r) or b.events[j]["type"] != op["type"]:
        return
    if case[0] == "bool":
        if op["type"] != "bool":
            return
    elif case[0] == "variant":
        if case[4] != j or b.events[j]["op"] != "Discriminant" or not b.events[j]["input"]:
            return
    else:
        return
    return case, [r, j]


def region_path(b, i, starts, exits):
    """Reach an exit without crossing the region boundary or renewing the loan."""
    q = b.events[i]
    cut = {tuple(pt) for pt, loan in b.raw["region_exits"] if loan == q["loan"]}
    todo = list(starts)
    seen = set()
    while todo:
        pt = todo.pop()
        block = b.blocks[pt[0]]
        if pt in seen or pt in cut or not block["real"] or block["cleanup"] or list(pt) == q["at"]:
            continue
        seen.add(pt)
        if pt in exits:
            return exits[pt]
        todo.extend(edges(b, list(pt)))


def dual(b, i, n, case, steps):
    e = b.events[n]
    k, dest = case[2:4]
    other = only(to for to in edges(b, e["at"]) if to != (dest, 0))
    if not other or other[1] or other == (k, 0):
        return
    opposite = decision(b, k, other[0])
    if not opposite or opposite[0][0] != case[0] or opposite[0][1] == case[1] or opposite[1] != steps:
        return
    later = {tuple(b.events[j]["at"]): j for j in b.kind["LoanEnd"] if edge_matches(b, i, j)}
    future = region_path(b, i, [other], later)
    if future is None or future == n:
        return
    before = steps[-1]
    if case[0] == "variant":
        if {v["name"] for v in b.events[before]["variants"]} != {case[1], opposite[0][1]}:
            return
        return " for " + case[1] + " and continues for " + opposite[0][1] + ".", [future]
    source = using(b, before)
    label = spelling(b, k)
    if source is None or not label or b.site(before)["span"] != b.site(n)["span"]:
        return
    p = b.events[source]["place"]
    if (p["projection"] or b.events[source]["k"] != "Copy" or b.events[source]["type"] != "bool"
            or not resolved_use(b, p["local"], b.site(n)["span"], True)):
        return
    tail = " when %s is %s and continues when %s is %s." % (
        label, str(case[1]).lower(), label, str(opposite[0][1]).lower())
    return tail, [source, future]


def names(b, i, n):
    """Every unqualified end must be the only one for that lender on this edge."""
    e = b.events[n]
    same = [j for j in b.peers(e["at"], "LoanEnd", e["place"])
            if b.events[j]["successor"] == e["successor"]]
    if same == [n]:
        yield ""
    p = b.events[i]["store"]
    l = p["local"]
    if not p["projection"] and b.root(l):
        for label in sorted({name for _, name in anchors(b, l)}):
            yield " created for " + label


def heading(b, n):
    from rv3_paths import cycle

    def test(m, seq, k, width):
        prefix = seq[k][0]
        each = prefix.startswith("On each pass where ") and cycle(b, b.events[n]["at"][0])
        return ((each or prefix.startswith(("When ", "In the "))) and prefix != "In the _ arm, "
                and at_edge(b, n)(m, seq, k, width))
    return test


def unique(t, hit):
    x, y = (seq[j] for seq, (j, _) in zip(t.words, hit[1:], strict=True))
    return (x[0] == y[0] and x[0] != "On this path, "
            and all(seq.count(s) == 1 for seq, s in zip(t.words, (x, y), strict=True)))


def after_loop(b, i, n):
    loop = exhaustion(b, n)
    if not loop:
        return
    case = only(c for c in outcomes(b, b.events[n]["at"][0])
                if c[1] == "None" and c[3] == b.events[n]["at"][0] and loop_result(b, c) is not None)
    if not case or not decision(b, *case[2:4]):
        return
    endings = [j for j in b.kind["LoanEnd"] if edge_matches(b, i, j) and not b.rows[j]["rule"]]

    def test(m, seq, k, width):
        prefix = seq[k][0]
        return ((prefix == exhaustion_prefix(b, case) or prefix == "After the loop, " and endings == [n])
                and check_path(b, n, m, prefix))

    return loop, [case[4], loop_result(b, case)], test


def proof(b, i, a, n):
    end = b.events[n]
    issue = b.events[i]
    l = issue["place"]["local"]
    if (not b.root(l) or not edge_matches(b, i, n) or not b.blocks[end["at"][0]]["real"]
            or b.blocks[end["successor"][0]]["cleanup"] or not b.blocks[end["successor"][0]]["real"]):
        return
    form = "immutable" if issue["kind"] == "Shared" else "mutable"
    if switch(b, n):
        test = decision(b, end["at"][0], end["successor"][0])
        if not test:
            return
        case, steps = test
        path = heading(b, n)
        loop = None
    else:
        result = after_loop(b, i, n)
        if not result:
            return
        loop, steps, path = result
    if region_path(b, i, edges(b, issue["at"]), {tuple(end["at"]): n}) != n:
        return
    for t in b.participants[l]:
        m = t.m
        if (m.role != "dot" or m.line != m.end or m.endpoints != (m.handle, None)
                or not (src := access_name(b, i, m)) or not (location := placement(b, n, m))
                or loop and (m.lane or b.d.stroke_lanes.get(m.id, "") or m.line != loop[3])):
            continue
        # A guard can release this loan into a following match arm.
        # Losing the fallback lane cannot turn that stroke into an
        # unconditional column at the same instruction.
        stroke = b.d.stroke_lanes.get(m.id)
        if stroke and stroke != m.lane:
            lane = stroke.split("/")[-1]
            x, y = b.site(n)["span"]
            if (b.d.legs.get((b.owner, lane), (None,))[-1] == "match"
                    and any(g[4] == b.owner and str(g[5]) == lane.split(".")[0]
                            and g[0] <= x < y <= g[1] for g in b.d.hir["guard"])):
                continue
        for suffix in names(b, i, n):
            stem = "[Tt]he " + form + " borrow of " + quote(src + suffix + " ends")
            hit = t.match(stem + " here[.]", stem + "[.]", context=path)
            if hit and unique(t, hit):
                reason = "loan ends on iterator exhaustion" if loop else "loan ends entering selected branch"
                return hit, reason, [i, a, *steps], location
            if loop or m.lane or not any(" and continues " in text for text in m.words):
                continue
            rest = dual(b, i, n, case, steps)
            if rest:
                phrase = stem + quote(rest[0])
                hit = t.match(phrase, phrase)
                if hit and unique(t, hit) and not any(seq[index][0] for seq, (index, _) in zip(t.words, hit[1:])):
                    return hit, "loan ends on one edge and continues on the other", [i, a, *steps, *rest[1]], location


def branch_ends(b):
    ends = defaultdict(list)
    for n in b.kind["LoanEnd"]:
        e = b.events[n]
        if (e["loan"] is not None and not b.rows[n]["rule"] and not b.reasons[n]
                and (switch(b, n) or "Desugaring(ForLoop)" in b.site(n)["lowering"])):
            ends[e["loan"]].append(n)
    for i in b.kind["Borrow"]:
        loan = b.events[i]["loan"]
        if loan not in ends:
            continue
        a = issue_store(b, i)
        if a is None or issued(b, a) != i:
            continue
        for n in ends[loan]:
            found = proof(b, i, a, n)
            if found:
                hit, reason, via, location = found
                b.record([n], [hit], reason, via=via, rows={b.by_target[hit[0]].m.line: location})
