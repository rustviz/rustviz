"""Map displayed anonymous columns without a product identity table."""
from bisect import bisect_right
from collections import defaultdict
from rv3_inventory import loc
from rv3_readback import Binding
from rv3_departures import routes


def written_result(d, mark, body, local):
    """The incoming function glyph links to a particular HIR call.

    Use this additional observation to separate different temporaries
    born and dropped on the same row. Missing links cannot eliminate
    an alternative. Identical calls with a shared glyph stay ambiguous.
    """
    from rv3_observe import only
    glyph = only(m for m in d.marks if m.role=="fn" and m.hit and m.endpoints==mark.endpoints
                 and m.line==mark.line and m.lane==mark.lane and m.symbols==mark.symbols)
    if not glyph or not d.tokens.get(glyph.handle):
        return
    raw = d.bodies[body]
    op = only(e for e in raw["events"] if e["k"] in ("CallResult","Assignment")
              and e["place"]==dict(local=local,projection=[]))
    if not op or op["k"]!="CallResult" or not op["callee"] or op.get("callable"):
        return
    src = raw["sites"][loc(op["at"])]
    app = only(w for w in d.hir["application"] if w[4]==body and list(w[:2])==src["span"])
    if not app or app[-2]!=op["arity"] or app[8]!=mark.line or src["macros"]:
        return
    token = app[6:8]
    name = d.source[slice(*token)].decode()
    leaf = op["callee"].split("::")[-1]
    if name.split("::")[-1]!=leaf:
        return
    return token in d.tokens[glyph.handle] and glyph.symbols[0] in (name,leaf)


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
    from rv3_words import clauses, path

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
            # A path prefix can mention an iterator even when it is the
            # yielded value (or a different temporary) that gets dropped.
            if any("this iterator" in path.sub("",s,count=1).lower()
                   for t in m.words for s in clauses(t)):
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
                    rows.update(routes(d, r).breaking(op))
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

    bodies = {}
    if d.hir["product_expr"]:
        from rv3_literals import immediate
        for h, members in marks.items():
            if not candidates.get(h) and (key:=immediate(d,members,bodies)):
                candidates[h].add(key)
    for h, choices in candidates.items():
        if len(choices)<2:
            continue
        for m in marks[h]:
            if m.role=="arrow" and m.endpoints[1]==h and m.endpoints[0]:
                from rv3_literals import distinguish
                if key:=distinguish(d,m,choices,bodies):
                    choices.intersection_update({key})
                continue
            if m.role!="arrow" or not m.hit or m.endpoints[0] or m.endpoints[1]!=h:
                continue
            links = {key:written_result(d,m,*key) for key in choices}
            if None not in links.values() and any(links.values()):
                choices.intersection_update(key for key,valid in links.items() if valid)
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
