"""Lexical endings on distinct normal paths.

MIR can put several StorageDead instructions at a single closing span.
A jump can have its own visible exit row. Alternatively a successful
let pattern can have a single lexical end irrespective of a later test.
The latter requires a complete cut of the normal graph after the write.
"""
from rv3_contact import column
from rv3_departures import routes
from rv3_destruction import single_runtime
from rv3_inventory import loc
from rv3_observe import WRITERS, only, quote
from rv3_paths import check_path, direct_outcome, written_row


def endpoint(b, n):
    e = b.events[n]
    p = e["place"]
    l = p["local"]
    site = b.site(n)
    block = b.blocks[e["at"][0]]
    return (not b.rows[n]["rule"] and not p["projection"] and b.v[l]["user"] and b.root(l)
            and not b.v[l]["guard_ref"] and block["real"] and not block["cleanup"]
            and site.get("ends_slot") == l and site["span"] == site["callsite"]
            and not site["macros"] and not site["lowering"])


def subject(b, n, m):
    """Anchor even a shared handle to the specific lexical binding."""
    l = b.events[n]["place"]["local"]
    key = m.binding
    if (m.role != "dot" or m.end != m.line or m.endpoints != (m.handle, None)
            or not key or (key.body, key.local) != (b.body, l)
            or b.d.by_definition.get((b.body, key.start, key.stop)) != key
            or (key.start, key.stop) not in b.d.tokens[m.handle]):
        return
    name = column(b, l, m)
    if name:
        return name
    # Two non-overlapping arms can reuse a column. Require the exact
    # declaration token and end of the enclosing HIR arm, and exclude
    # every other local linked to this handle at this storage boundary.
    if (b.binding(m, m.handle) or m.line != written_row(b, n) or m.column != key.name
            or m.column != b.d.columns.get(m.handle) or key.name != b.root(l)
            or key not in b.d.declared[m.handle] or len(b.d.declared[m.handle]) < 2):
        return
    x, y = b.site(n)["span"]
    arm = only(r for (owner, _), r in b.d.legs.items() if owner == b.body
               and r[0] <= key.start < key.stop <= x < y == r[1])
    if not arm:
        return
    for other in b.d.declared[m.handle]:
        if other == key:
            continue
        if any(s.get("ends_slot") == other.local and s["line"] == m.line
               for s in b.d.bodies[other.body]["sites"].values()):
            return
    return m.column


def complete_test(b, slot, ends):
    """Check both the successful and the short-circuited continuation."""
    v = b.v[slot]
    write = only(b.defs[slot])
    if (write is None or v["needs_drop"] or len(ends) < 2 or not v.get("pattern")
            or b.events[write]["place"]["projection"] or b.events[write]["k"] != "Assignment"
            or b.site(write)["span"] != v["source"]["span"] or b.site(write)["macros"]
            or not all(b.reaches(write, n) for n in ends)):
        return
    pat = tuple(v["pattern"]["span"])
    begin, stop = v["source"]["span"]
    if not pat[0] <= begin < stop <= pat[1]:
        return
    x, y = b.site(ends[0])["span"]
    test = only(t for t in b.d.hir["test"] if t[4] == b.owner and t[6:8] == pat)
    if not test:
        return
    arm = only(r for (owner, _), r in b.d.legs.items() if owner == b.owner and r[-1] == "if"
               and r[8] <= test[0] < test[1] < r[9] <= r[0] < x < y == r[1])
    if not arm or any(j[4] == b.owner and test[1] <= j[0] < j[1] <= y for j in b.d.hir["jump"]):
        return
    # Follow every normal edge until an end is reached. Reject an early
    # return, an uncovered edge, a back edge or a second end on the path.
    cuts = {b.events[n]["at"][0]: n for n in ends}
    if len(cuts) != len(ends):
        return
    tested = False
    reached = set()
    active = set()
    done = set()

    def visit(k):
        nonlocal tested
        if k in active:
            return False
        if k in done:
            return True
        block = b.blocks[k]
        if not block["real"] or block["cleanup"]:
            return False
        if k in cuts:
            reached.add(cuts[k])
            return True
        branches = [p for p in block["targets"] if not b.blocks[p[0]]["cleanup"]]
        if not branches:
            return False
        if len(branches) > 1:
            a, z = b.sites[loc(block["end"])]["span"]
            if (not test[1] <= a < z <= arm[9] or len(branches) != 2 or branches[0] == branches[1]
                    or not all(direct_outcome(b, k, to) for to, _ in branches)):
                return False
            tested = True
        active.add(k)
        if not all(pos == 0 and to not in block.get("invalid", ()) and visit(to)
                   for to, pos in branches):
            return False
        active.remove(k)
        done.add(k)
        return True

    if not visit(b.events[write]["at"][0]) or not tested or reached != set(ends):
        return
    for t in b.participants[slot]:
        m = t.m
        if m.lane or m.line != written_row(b, ends[0]) or any(len(s) != 1 or s[0][0] for s in t.words):
            continue
        label = subject(b, ends[0], m)
        if label and (hit := t.match(quote(label + " goes out of scope."), quote(label + " leaves scope."))):
            b.record(ends, [hit], "single let binding ends after either outcome of the next test", via=[write])
            return


def previous_break(b, n):
    """The actual break operand, followed by a linear scope exit."""
    e = b.events[n]
    l = e["place"]["local"]
    a = b.v[l]["source"]["span"][1]
    z = b.site(n)["span"][1]
    jumps = [r for r in b.d.hir["jump"] if r[4] == b.owner and r[-1] == "break"
             and a <= r[0] < r[1] <= z]
    if not jumps:
        return
    k, end = e["at"]
    seen = set()
    while k not in seen:
        if not b.blocks[k]["real"] or b.blocks[k]["cleanup"]:
            return
        seen.add(k)
        for pos in reversed(range(end)):
            pt = loc([k, pos])
            for j in b.at.get(pt, ()):
                op = b.events[j]
                if op["k"] not in WRITERS:
                    continue
                x, y = b.site(j)["span"]
                jump = only(r for r in jumps if r[0] <= x < y == r[1])
                if (not jump or b.site(j)["macros"] or b.site(j)["lowering"]
                        or op["place"]["projection"] or op["place"]["local"] == l):
                    return
                if jump[0] == x:
                    if not (op["op"] == "Use" and op["constant"] and op["unit"]
                            and any(c[4:6] == (b.owner, jump[6]) and c[0] < a <= x < y <= z <= c[1]
                                    for c in b.d.hir["cycle"])):
                        return
                elif op["unit"] or not any(
                        r[4] == b.owner and r[0] < a <= jump[0] < y <= z == r[1]
                        and r[10] <= b.v[op["place"]["local"]]["source"]["span"][0] < r[11]
                        for r in b.d.hir["initializer"]):
                    return
                return j, jump
        prev = only(b.pred.get((k, 0), ()))
        if not prev:
            return
        targets = b.blocks[prev[0]]["targets"]
        if (k in b.blocks[prev[0]].get("invalid", ())
                or [t for t in targets if not b.blocks[t[0]]["cleanup"]] != [[k, 0]]):
            return
        k, end = prev[0], prev[1] + 1


def arrival(b, n):
    e = b.events[n]
    exits = routes(b.d, b.raw).origins(e["at"])
    if len(exits) != 1:
        return
    leave, = exits
    if leave:
        write = only(b.peers(leave.write, WRITERS, dict(local=0, projection=[])))
        if write is not None:
            return leave.line, leave.span, write, leave
        return
    br = previous_break(b, n)
    if br:
        write, jump = br
        return jump[2], jump[:2], write, None
    return written_row(b, n), b.site(n)["span"], None, None


def receipt(b, n, route):
    row, span, jump, leave = route
    l = b.events[n]["place"]["local"]
    for t in b.participants[l]:
        m = t.m
        if m.line != row or not routes(b.d, b.raw).lane(m, span):
            continue
        name = subject(b, n, m)
        if not name:
            continue

        def selected(view, words, pos, size):
            cue = words[pos][0]
            if cue == "On this path, " and not view.lane:
                return False
            if jump is not None and not cue and not view.lane:
                return False
            return check_path(b, n, view, cue, leave)

        hit = t.match(quote(name + " goes out of scope."), quote(name) + r" (?:leaves|goes out of) scope\.",
                      context=selected)
        if hit and t.words[0][hit[1][0]][0] == t.words[1][hit[2][0]][0]:
            yield hit, name


def retained(b, n, part):
    """Only an adjacent, unguarded whole drop with one retained call."""
    end = b.events[n]
    slot = end["place"]["local"]
    drop = only(i for i in b.users[slot] if b.events[i]["k"] == "DropSite"
                and b.events[i]["place"] == end["place"] and b.events[i]["normal"] == end["at"]
                and b.site(i)["span"] == b.site(n)["span"])
    if drop is None or b.rows[drop]["rule"]:
        return
    runtime = single_runtime(b, drop)
    if runtime is None:
        return
    (target, left, right), name = part
    t = b.by_target[target]
    tails = []
    for seq, pos in zip(t.words, (left, right), strict=True):
        start = pos[0]
        if (start + 1 >= len(seq) or seq[start][1] != name + " goes out of scope."
                or seq[start + 1][0]):
            return
        tails.append(seq[start + 1][1])
    if tails not in (["Its resource is dropped.", "Resource dropped."],
                     ["Its value is dropped.", "Value dropped."]):
        return
    return drop, runtime, (target, [left[0], 2], [right[0], 2])


def exits(b):
    for l in sorted({b.events[i]["place"]["local"] for i in b.kind["ScopeEnd"] if not b.reasons[i]}):
        ends = [n for n in b.users[l] if b.events[n]["k"] == "ScopeEnd"]
        if (not ends or not all(endpoint(b, n) for n in ends)
                or len({tuple(b.site(n)["span"]) for n in ends}) != 1):
            continue
        arrivals = {n: arrival(b, n) for n in ends}
        if not all(arrivals.values()):
            continue
        if len({r[0] for r in arrivals.values()}) < len(ends):
            if all(r[2] is None for r in arrivals.values()) and not any(b.reasons[n] for n in ends):
                complete_test(b, l, ends)
            continue
        found = {n: only(receipt(b, n, r)) for n, r in arrivals.items()}
        if not all(found.values()):
            continue
        via = [r[2] for r in arrivals.values() if r[2] is not None]
        rows = {r[0]: "written exit ending storage" for r in arrivals.values() if r[2] is not None}
        for n, part in found.items():
            if b.reasons[n]:
                continue
            refs = [part[0]] + [other[0] for j, other in found.items() if j != n]
            b.record([n], refs, "lexical end at a distinct exit", via=via + [j for j in ends if j != n],
                     rows=rows)
            if proof := retained(b, n, part):
                drop, runtime, hit = proof
                if not b.reasons[drop] and not b.reasons[runtime]:
                    b.record([drop, runtime], [hit, *refs[1:]], "retained drop at a distinct exit",
                             via=via + ends, rows=rows)
