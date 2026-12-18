"""Map displayed anonymous columns without a product identity table."""
from bisect import bisect_right
from collections import defaultdict
from rv3_inventory import loc
from rv3_readback import Binding
from rv3_departures import routes


def iterators(r):
    """Identify the compiler's *actual* iterator binding.

    The identifier "iter" is also a perfectly good student name. Check
    the operand of the assignment, the specific IntoIterator output,
    and the compiler-generated loan in the same for construct.
    """
    calls = {}
    definitions = defaultdict(list)
    moved = defaultdict(list)
    lent = defaultdict(list)
    for e in r["events"]:
        p = e["place"]
        l = p["local"]
        if p["projection"] or not l:
            continue
        at = loc(e["at"])
        if e["k"] in ("CallResult", "Assignment"):
            definitions[l].append(at)
        if e["k"] == "CallResult" and r["blocks"][e["at"][0]].get("lang") == "IntoIterator":
            calls[l] = at
        elif e["k"] in ("Move", "Copy"):
            moved[at].append(l)
        elif e["k"] in ("Borrow", "Reservation"):
            lent[l].append(at)
    for l, sites in definitions.items():
        if len(sites) != 1 or not r["vars"][l].get("names"):
            continue
        at, = sites
        if len(moved[at]) != 1:
            continue
        src, = moved[at]
        if src not in calls or definitions[src] != [calls[src]]:
            continue
        span = r["sites"][at]["callsite"]

        def lowered(where):
            site = r["sites"][where]
            return "Desugaring(ForLoop)" in site["lowering"] and site["callsite"] == span

        if lowered(at) and lowered(calls[src]) and any(map(lowered, lent[l])):
            yield l


def bind_temporaries(d):
    # The display counter is not a local number. Use the column link
    # only to group strokes, dots, and incoming and outgoing arrows.
    slots = {h for h, text in d.columns.items() if text.startswith("(temporary")}
    d.temp_options = defaultdict(set)
    d.iterators = set()
    if not slots:
        return {}
    marks = defaultdict(list)
    receipts = defaultdict(set)
    drops = defaultdict(set)
    retained = defaultdict(set)
    loops = set()
    for m in d.marks + [m for m, _ in d.strokes]:
        if not m.line:
            continue
        if m.handle in slots:
            marks[m.handle].append(m)
            if m.role == "dot" and m.words and any("drop" in t for t in m.words):
                drops[m.handle].add(m.line)
                if any("Rust drops this " in t for t in m.words):
                    retained[m.handle].add(m.line)
            if any("this iterator" in t.lower() for t in m.words):
                loops.add(m.handle)
        if m.role == "arrow":
            for dst, h in enumerate(m.endpoints):
                if h in slots:
                    marks[h].append(m)
                    if dst:
                        receipts[h].add(m.line)
    candidates = d.temp_options
    for body, r in d.bodies.items():
        active = {tuple(e["at"]) for e in r["runtime"] if e["at"] and not e["cleanup"]}
        it = set(iterators(r))
        d.iterators.update((body, l) for l in it)
        by_local = defaultdict(list)
        for e in r["events"]:
            if e["k"] not in ("CallResult", "Assignment", "DropSite"):
                continue
            bb = r["blocks"][e["at"][0]]
            if bb["cleanup"] or not bb["real"]:
                continue
            if e["k"] == "DropSite" and (tuple(e["at"]) not in active
                    and not (e["drop_live"] and e["initialized"])):
                continue
            l = e["place"]["local"]
            if not l or e["place"]["projection"]:
                continue
            v = r["vars"][l]
            if v["arg"] or (v.get("names") and l not in it) or v.get("guard_ref") or v.get("static"):
                continue
            by_local[l].append(e)
        for l, ops in by_local.items():
            src = r["vars"][l]["source"]
            starts = {src["line"]}
            ends = set()
            kept = set()
            for op in ops:
                if op["k"] == "DropSite":
                    rows = routes(d, r).end_rows(op)
                    ends.update(rows)
                    if tuple(op["at"]) in active:
                        kept.update(rows)
                else:
                    site = r["sites"][loc(op["at"])]
                    starts.update(range(site["line"], bisect_right(d.offs, site["callsite"][1]-1)+1))
            if not ends:
                continue
            for h, members in marks.items():
                if (h in loops) != (l in it) or not receipts[h] <= starts:
                    continue
                # The only visible point may be the drop itself.
                first = min(m.line for m in members)
                if first not in starts and (first not in drops[h] or min(starts) > first):
                    continue
                last = max(m.end for m in members)
                if not drops[h] <= ends or last not in ends or not retained[h] <= kept:
                    continue
                candidates[h].add((body, l))

    # Require a unique assignment of actual locals. The displayed
    # counter and order of columns cannot distinguish two candidates.
    result = {}
    while True:
        forces = defaultdict(list)
        for h, choices in candidates.items():
            if h not in result and len(choices) == 1:
                forces[next(iter(choices))].append(h)
        solved = {hs[0]: key for key, hs in forces.items() if len(hs) == 1}
        if not solved:
            break
        for h, (body, l) in solved.items():
            source = d.bodies[body]["vars"][l]["source"]
            result[h] = Binding(body, l, d.columns[h], *source["callsite"], source["line"])
        for h, choices in candidates.items():
            if h not in solved:
                choices.difference_update(solved.values())
    return result
