"""Direct uses ending on a failed test or at entry to an arm.

A failed let test can share its target with another failure. Identify
the precise outgoing edge and any preceding successes. At an implicit
else, the drawing can put the dot at the closing brace of the if.
"""
from rv3_borrows import erased, issued
from rv3_boundaries import edges
from rv3_contact import anchors
from rv3_end_origins import chain_binding, chain_terms, placement, switch, tested_lane
from rv3_inventory import loc
from rv3_link_branch_ends import decision, unique
from rv3_link_caller_edges import named, option, path
from rv3_link_prepared_refs import anchored
from rv3_observe import only, quote
from rv3_paths import joint, outcomes, written_row
from rv3_transfers import using


def dot(b, l, m, label):
    key = m.binding
    if (m.line != m.end or m.endpoints != (m.handle, None) or not key
            or m.symbols[0].partition("@")[0] != label or m.symbols[1]
            or not anchored(b, m) or b.d.by_definition.get((b.body, key.start, key.stop)) != key):
        return
    if b.v[l]["arg"] and not only(h for h in b.d.hir["parameter"] if h[4] == b.owner
                                  and h[5] + 1 == l and h[0] <= key.start < key.stop <= h[1]):
        return
    return {s.lane for s, _ in b.d.strokes if s.hit and s.handle == m.handle and s.end == m.line}


def failure(b, n):
    """A bound Some field on success and this precise None edge on failure."""
    proof = chain_binding(b, n)
    if not proof:
        return
    test, case, _ = proof
    if (case[:2] != ("variant", "None") or test[6:8] != tuple(b.site(n)["span"])
            or test[10:12] != tuple(b.site(case[4])["span"])):
        return
    branch = only(h for h in b.d.hir["leg"] if h[4] == b.owner and h[6] == 0 and h[-1] == "if"
                  and h[11] <= test[0] < test[1] <= h[12])
    if branch:
        return branch, test, case


def sequence(b, n, branch, test, case):
    """A plain None heading identifies only the first let on this condition."""
    _, _, k, z, _ = case
    previous = []
    earlier = sorted(t for t in b.d.hir["test"] if t[4] == b.owner
                     and branch[11] <= t[0] < t[1] <= test[0])
    for t in earlier:
        prior = only(c for c in outcomes(b, k) if c[:2] == ("variant", "Some")
                     and tuple(b.site(c[4])["span"]) == t[10:12]
                     and tuple(b.sites[loc(b.blocks[c[2]]["end"])]["span"]) == t[6:8])
        if not prior or not decision(b, *prior[2:4]) or not option(b, prior[4]):
            return
        previous.append(prior)
    successes = [c for c in outcomes(b, k) if c[:2] == ("variant", "Some")]
    expected = [c for c in successes
                if branch[11] <= b.site(c[4])["span"][0] < b.site(c[4])["span"][1] <= test[0]]
    if set(expected) != set(previous):
        return
    # An earlier let-else can supply the first Some in an explicitly
    # ordered pair. Require the scrutinee and pattern of that statement.
    if not previous and len(successes) == 1:
        c, = successes
        span = b.sites[loc(b.blocks[c[2]]["end"])]["span"]
        x, y = b.site(c[4])["span"]
        f = only(f for f in b.d.hir["failure"] if f[4] == b.owner and f[10:12] == tuple(span)
                 and f[11] <= x < y <= f[0] and f[7] <= test[0])
        if f and decision(b, *c[2:4]) and option(b, c[4]):
            previous.append(c)
    context = named(b, n)

    def valid(m, seq, j, width):
        terms = chain_terms(seq[j][0])
        if not terms or terms.count("matching Some") != len(previous):
            return False
        if previous and (terms[-1] != "matching None" or
                         not joint(b, [*previous, case], terms, edge=(k, z))):
            return False
        return context(m, seq, j, width)

    return valid, [c[4] for c in previous]


def placed(b, n, m, branch, lanes):
    if not lanes or m.lane not in lanes or m.line != written_row(b, n) or not placement(b, n, m):
        return False
    if not m.lane:
        return not any(a.split("/")[-1] == str(branch[5]) + ".1" for a in lanes)
    if tested_lane(b, n, m) == "None exit":
        return True
    # The test of an else-if can sit at the start of the outer else.
    outer = b.d.legs.get((b.owner, m.lane))
    return bool(outer and outer[-1] == "else" and outer[:2] == branch[7:9] and outer[2] == m.line)


def local(b, n, l):
    e = b.events[n]
    v = b.v[l]
    w = only(b.defs[l])
    data = failure(b, n)
    if (v["arg"] or not v["ref"] or not b.root(l) or w is None or not data
            or b.events[w]["place"] != e["place"] or not b.reaches(w, n)
            or erased(b.events[w]["type"]) != v["ty"]):
        return
    origin = issued(b, w) if b.events[w]["op"] == "Ref" else using(b, w)
    if origin is None:
        return
    branch, test, case = data
    result = decision(b, *case[2:4])
    if not result or result[0] != case:
        return
    r, j = result[1]
    op = b.events[r]
    steps = option(b, j)
    chain = sequence(b, n, branch, test, case)
    if (not steps or not chain or op["k"] != "Move" or not op["move_out"] or b.definition(r) != j
            or b.v[op["place"]["local"]]["ty"] != op["type"]):
        return
    context, earlier = chain
    for t, label in anchors(b, l):
        m = t.m
        lanes = dot(b, l, m, label)
        if not placed(b, n, m, branch, lanes):
            continue
        tail = "no more direct uses of the current reference in " + label + "."
        hit = t.match(quote("there are " + tail), quote(tail), context=context)
        if hit and unique(t, hit):
            yield [n], hit, "direct use ends at the failed let test", [origin, w, r, *steps, *earlier]


def implicit(b, n, m, lanes, result):
    case = result[0]
    if case[:2] == ("bool", False):
        h = only(h for h in b.d.hir["leg"] if h[4] == b.owner and h[6] == 0 and h[-1] == "if"
                 and h[11:13] == tuple(b.site(n)["span"]))
    else:
        data = failure(b, n)
        if not data or data[2] != case or data[1][:2] != data[0][11:13]:
            return
        h = data[0]
    if (not h or h[1] != h[8] or not h[3] == h[10] == m.line or h[9] >= m.line
            or b.d.source[h[1] - 1:h[1]] != b"}"
            or any(x[4:6] == h[4:6] and x[6] for x in b.d.hir["leg"])):
        return
    if not m.lane:
        target = b.sites[loc(b.events[n]["successor"])]
        if (lanes == {""} and not target["macros"] and target["span"] == target["callsite"]
                and target["span"] == [h[1] - 1, h[1]] and target["line"] == m.line):
            return "implicit else at the closing brace"
        return
    parts = m.lane.split("/")
    outer = [b.d.legs.get((b.owner, p)) for p in parts[:-1]]
    if (parts[-1] == str(h[5]) + ".1" and m.lane in lanes
            and all(x and x[0] <= h[7] < h[8] <= x[1] for x in outer)
            and any(s.hit and s.handle == m.handle and s.lane == m.lane and s.end == m.line
                    and s.line == h[9] for s, _ in b.d.strokes)):
        return "implicit else at the closing brace"


def arm(b, n, m, lanes, result):
    """Require the normal successor itself to start inside the selected HIR arm."""
    e = b.events[n]
    target = b.sites[loc(e["successor"])]
    lo, hi = target["span"]
    if target["macros"] or target["callsite"] != target["span"]:
        return
    if result:
        if result[0][:2] != ("variant", "None"):
            return
        pattern = b"None"
    else:
        if e["successor"][0] != b.blocks[e["at"][0]]["otherwise"]:
            return
        pattern = b"_"
    h = only(h for h in b.d.hir["leg"] if h[4] == b.owner and h[-1] == "match"
             and h[7] == b.site(n)["span"][0] and h[0] <= lo < hi <= h[1]
             and h[2] == h[13] == m.line and b.d.source[h[11]:h[12]] == pattern)
    if not h:
        return
    lane = str(h[5]) + "." + str(h[6])
    if (m.lane == lane and lane in lanes) or (not m.lane and lanes == {""}):
        return "entry to the selected match arm"


def parameter(b, n, l, steps):
    other, via = steps
    e = b.events[n]
    result = decision(b, e["at"][0], e["successor"][0])
    for t, label in anchors(b, l):
        m = t.m
        lanes = dot(b, l, m, label)
        if not lanes or m.line <= written_row(b, n):
            continue
        reason = arm(b, n, m, lanes, result) or result and implicit(b, n, m, lanes, result)
        if not reason:
            continue
        hit = t.match(quote("no further direct use of the reference parameter " + label + " is needed."),
                      quote("no further direct use of " + label + "."), context=named(b, n))
        if hit and unique(t, hit):
            yield [n, other], hit, reason, via


def use_edges(b):
    for n in b.kind["ReferenceBranch"]:
        e = b.events[n]
        p = e["place"]
        if (e["imaginary"] or p["projection"] or not switch(b, n) or b.site(n)["macros"]
                or b.site(n)["callsite"] != b.site(n)["span"] or b.reasons[n] or b.rows[n]["rule"]
                or e["successor"][1] or not b.blocks[e["successor"][0]]["real"]
                or len(set(edges(b, e["at"]))) != 2 or tuple(e["successor"]) not in edges(b, e["at"])):
            continue
        l = p["local"]
        steps = path(b, n)
        proof = only(parameter(b, n, l, steps) if steps else local(b, n, l))
        if proof:
            events, hit, why, via = proof
            b.record(events, [hit], why, via=via, rows={b.by_target[hit[0]].m.line: why})
