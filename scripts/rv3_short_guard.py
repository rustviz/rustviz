"""Recover lazy guard outcomes from the normal MIR graph.

Follow RefForGuard to the actual pattern binding. Stop at an instruction
inside the arm, or at StorageDead of that binding before reaching the
arm. In particular a switch inside the arm is not a guard test. Use raw
region exits to distinguish an end on a shortcut from a live shortcut.
"""
from typing import NamedTuple

from rv3_guard_positions import identity, lender
from rv3_inventory import loc
from rv3_observe import Body, only
from rv3_scope_exits import forced


class Trial(NamedTuple):
    view: int
    borrow: int
    guard: tuple
    name: str
    row: int
    tests: dict
    ends: dict
    entry: tuple
    failures: dict
    releases: dict


def trial(b, n, *, single_input=False):
    from rv3_guard_ends import switches
    record = identity(b, n)
    if not record:
        return
    v, _, g, name = record
    holder = b.events[v]["place"]
    l = holder["local"]
    if (g[2] != g[3] or not b.v[l]["ref"] or b.v[l]["needs_drop"] or holder["projection"]
            or b.v[l]["guard_ref"] or b.root(l) != name):
        return
    row = only(i for i, line in b.d.physical.items() if line == g[2])
    i = only(j for j in b.kind["Borrow"] if b.events[j]["store"] == holder)
    if not row or i is None:
        return
    issue = b.events[i]
    loan = issue["loan"]
    at, view = issue["at"], b.events[v]["at"]
    if (loan is None or b.site(i)["span"] != b.site(v)["span"]
            or not forced(b, at[0], view[0]) or (at[0] == view[0] and at[1] >= view[1])
            or not any(q["loan"] == loan and q["at"] == at and q["store"] == holder
                       and q["place"] == issue["place"] and q["kind"] == issue["kind"]
                       for q in b.raw["loans"])):
        return
    ends = {tuple(b.events[j]["at"]): j for j in b.users[l] if b.events[j]["k"] == "ScopeEnd"
            and b.events[j]["place"] == holder and b.rows[j]["lane"] == "normal"
            and b.site(j).get("ends_slot") == l}
    if len(ends) < 2:
        return
    leg = b.d.legs[b.owner, f"{g[5]}.{g[6]}"]
    if g[1] > leg[0]:
        return
    stops = {tuple(where) for where, q in b.raw["region_exits"] if q == loan}

    def advance(start):
        # A linear run may include calls. Ignore unwinding and reject
        # unresolved choices or a cycle before the next decision.
        k, j = start
        seen = set()
        expired = []
        while k not in seen:
            seen.add(k)
            bb = b.blocks[k]
            if bb["cleanup"] or not bb["real"]:
                return
            for h in range(j, bb["end"][1] + 1):
                point = k, h
                if point in stops:
                    expired.append(point)
                if point in ends:
                    return "failed", point, expired
                site = b.sites[loc(point)]
                a, z = site["callsite"]
                if leg[0] <= a < z <= leg[1]:
                    return "passed", point, expired
            if bb.get("switch"):
                a, z = site["span"]
                if g[0] <= a < z <= g[1] and switches(b, (a, z)):
                    return "test", k, expired
                return
            normal = only((dest, pos) for dest, pos in bb["targets"]
                          if not b.blocks[dest]["cleanup"] and dest not in bb.get("invalid", ()))
            if not normal:
                return
            k, j = normal

    first = advance(at)
    if not first or first[0] != "test" or not forced(b, view[0], first[1]):
        return
    pending = [first[1]]
    found = {}
    failures, releases, entries = {}, {}, set()
    continuous = not first[2]
    while pending:
        k = pending.pop()
        if k in found:
            continue
        end = b.blocks[k]["end"]
        span = tuple(b.sites[loc(end)]["span"])
        check, edges = switches(b, span)
        if check != k:
            return
        found[k] = {}
        for value, dest in edges.items():
            step = advance((dest, 0))
            if not step:
                return
            event, where, expired = step
            found[k][value] = event, where
            if event == "failed":
                failures[k, value] = ends[where]
                release = only(j for j in b.peers(end, "LoanEnd", issue["place"])
                               if b.events[j]["loan"] == loan and not b.events[j]["imaginary"]
                               and b.events[j]["successor"] == [dest, 0])
                if expired == [(dest, 0)] and release is not None:
                    releases[k, value] = release
            elif event == "passed":
                continuous &= not expired
                entries.add(where)
            else:
                continuous &= not expired
                if span[1] > b.sites[loc(b.blocks[where]["end"])]["span"][0]:
                    return
                pending.append(where)
    if not failures or len(entries) != 1:
        return
    if single_input:
        # The only test is a copy of the resolved input. Follow the
        # two edges independently of the source spelling of a negation.
        from rv3_guard_ends import input_name
        block = only(found)
        if (block is None or not b.v[l]["immutable_ref"] or len(ends) != 2
                or len(failures) != 1 or not input_name(b, block)
                or {event for event, _ in found[block].values()} != {"failed","passed"}):
            return
    elif len(found) < 2:
        return
    return Trial(v, i, g, name, row, found, ends, entries.pop(), failures,
                 releases if continuous else {})


def scope_pair(b, t):
    """Require exactly two retirements, one for each outcome."""
    if not t or len(t.ends) != 2:
        return
    failure = only(set(t.failures.values()))
    success = only(j for (k, _), j in t.ends.items() if forced(b, t.entry[0], k))
    if (failure is None or success is None or success == failure
            or b.site(failure)["span"] != b.site(success)["span"]):
        return
    return {False: failure, True: success}, t.row, t.name


def heading(b, t, edge):
    """Walk back from the selected failed edge. A merged suffix is
    not an assertion that every test on one path was evaluated."""
    from rv3_guard_ends import input_name
    terms = []
    seen = set()
    k, value = edge
    while k not in seen:
        name = input_name(b, k)
        if not name or any(n == name for n, _ in terms):
            return
        terms.append((name, value))
        seen.add(k)
        if k == next(iter(t.tests)):
            parts = [f"{n} is {str(v).lower()}" for n, v in reversed(terms)]
            if 2 <= len(parts) <= 3:
                return "When " + ", ".join(parts[:-1]) + " and " + parts[-1] + ", "
            return
        prev = only((i, result) for i, edges in t.tests.items() for result, dest in edges.items()
                    if dest == ("test", k))
        if not prev:
            return
        k, value = prev


def release(b, t, m):
    source = b.events[t.borrow]
    g = t.guard
    if (not m.hit or not m.binding or m.role != "dot" or m.line != m.end or g[2] != m.line
            or m.binding.body != b.body or m.binding.local != source["place"]["local"]
            or m.endpoints != (m.handle, None)
            or b.d.columns.get(m.handle) != m.column or b.binding(m, m.handle) != m.binding
            or len(t.failures) != 1 or t.releases.keys() != t.failures.keys()):
        return
    key = source["store"]
    desc = lender(b, t.borrow, t.view, m)
    kind = {"Shared": "immutable", "Mut { kind: Default }": "mutable"}.get(source["kind"])
    if not desc or not kind or b.v[key["local"]]["immutable_ref"] != (kind == "immutable"):
        return
    lane = m.lane.split("/")[-1]
    prefix = heading(b, t, next(iter(t.failures)))
    # With a second guarded arm there can be two fallback bodies.
    # On the attempted arm require the named failure *and* the
    # binding this loan established. No claim about the next arm.
    if (prefix and lane == f"{g[5]}.{g[6]}" and any(
            p[4:6] == g[4:6] and p[6] > g[6] for p in b.d.hir["guard"])):
        words = f"{prefix}the {kind} borrow of {desc} created for {t.name} ends"
        return words + " here.", words + "."
    if lane != f"{g[5]}.{g[6] + 1}":
        return
    head = prefix if prefix and len(t.tests) == 2 else f"If the guard fails on L{t.row}, "
    arm = "first arm" if g[6] == 0 else "arm"
    words = (head + f"the {kind} borrow of {desc} ends here. "
             f"It continues into the {arm} if the guard succeeds.")
    return words, words


def inspect(d, visible):
    verified = set()
    for owner in {g[4] for g in d.hir["guard"] if g[2] == g[3]} & d.bodies.keys():
        b = Body(d, d.bodies[owner], visible)
        for n in b.kind["GuardView"]:
            t = trial(b, n)
            if not t or len(t.failures) != 1 or t.releases.keys() != t.failures.keys():
                continue
            local = b.events[t.borrow]["place"]["local"]
            for m in d.marks:
                if (not m.binding or m.binding.body != owner or m.binding.local != local
                        or m.line != t.guard[2] or m.role != "dot"
                        or not any("continues when " in s or "continues into the " in s
                                   or "borrow of " in s and "ends here." in s for s in m.words)):
                    continue
                expected = release(b, t, m)
                if tuple(m.words) == expected:
                    verified.add(m.id)
                    d.stats["lazy guard release"] += 1
                else:
                    d.flag(m, "lazy guard release", [t.borrow, list(t.releases.values()), expected])
    return verified
