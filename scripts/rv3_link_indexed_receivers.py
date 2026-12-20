"""Distinct checked method receivers on a shared hover.

Each MIR Ref, its scratch assignment, Move to argument 1 and normal
return must independently belong to that call. Require distinct
literal positions and read both complete streams in execution order.
"""
from collections import defaultdict

from rv3_borrows import erased
from rv3_contact import column, on_site, resolved_use
from rv3_link_builtin import checked, continuous, input_call, move, retires
from rv3_link_issuance import unique_path
from rv3_link_o_indexed import denotation, origin
from rv3_link_patterns import path_to
from rv3_observe import LEND, only
from rv3_paths import check_path, written_row


def receiver(b, i):
    q = b.events[i]
    if (q["k"] != "Borrow" or q["kind"] != "Shared" or q["loan"] is not None
            or b.site(i)["macros"] or not (proof := origin(b, i))):
        return
    a, bounds, shape = proof
    use, field, indirect, behind, tail = shape
    l = q["place"]["local"]
    if (field is not None or tail is not None or indirect == behind or not b.scratch(q["store"]["local"])
            or not resolved_use(b, l, list(use[:2]), True)
            or erased(b.events[a]["type"]) != b.v[q["store"]["local"]]["ty"]):
        return
    # Bounds ties the literal to the projected local, to both operands
    # of the assertion, and to its normal edge to this borrow.
    key = bounds[0]
    pos = b.events[key]["usize"]
    op = only(h for h in b.d.hir["operation"] if h[4] == b.owner
              and h[-1] == "index" and h[:2] == tuple(b.site(i)["span"]))
    idx = b.events[key]["place"]["local"]
    size = b.events[bounds[1]]["usize"]
    if (not op or checked(b, i, op, idx, size, base=l) != key
            or not b.events[a]["auto_ref"] or b.events[a]["unsize_slice"]):
        return
    n = move(b, a, "Call")
    c = input_call(b, a, n) if n is not None else None
    if (not c or c.args != {1: n} or len(c.block["arguments"]) != 1
            or c.written[-1] != "method" or not c.block["method"] or c.target() != c.function
            or c.written[0] != use[0] or c.written[2] != c.written[3]
            or c.block["arguments"][0] != b.site(i) or c.block["callee"] != b.events[c.result]["callee"]
            or c.site["span"] != list(c.written[:2]) or b.site(n) != c.site
            or b.source(i) != b.root(l)+"["+str(pos)+"]"):
        return
    if b.events[n]["ordinal"] != 1 or b.events[n]["fields"]:
        return
    end = retires(b, i, c)
    if end is None or not continuous(b, i, end):
        return
    return c, shape, pos, [i, a, n, end], bounds


def captions(b, l, calls, t):
    m = t.m
    if (m.role != "dot" or not m.binding or m.line != m.end or m.endpoints != (m.handle, None)
            or m.lane or not (root := column(b, l, m)) or m.symbols != (root, "")):
        return
    u = only(u for u in b.lines[m.line] if u.m.role == "call" and u.m.handle == m.handle)
    if (not u or u.m.lane or u.m.line != u.m.end or u.m.binding != m.binding
            or u.m.symbols != m.symbols or u.m.endpoints != m.endpoints or u.m.column != root
            or m.column != root or b.d.chosen.get(m.handle) != m.binding
            or b.d.by_definition.get((b.body, m.binding.start, m.binding.stop)) != m.binding
            or u.words != t.words):
        return
    rows, claims = [], []
    for c, shape, pos, ids, checked in calls:
        i, a, n, end = ids
        lo = len(rows)
        if lo >= len(t.words[0]):
            return
        cue = t.words[0][lo][0]
        if cue == "On this path, ":
            return
        for mark in (m, u.m):
            if (shape[0][:2] not in b.d.tokens[mark.handle] or not denotation(b, i, mark, shape)
                    or not unique_path(b, i, mark, cue)
                    or not all(on_site(b, k, mark) and check_path(b, k, mark, cue) for k in [*ids, c.result])):
                return
        place = ("*" if shape[3] else "") + f"{root}[{pos}]"
        fn = c.function
        rows.append((cue, f"{fn} borrows {place} immutably.",
                     ("i" if cue else "I") + f"mmutable borrow of {place} for {fn}."))
        last = list(b.peers(b.events[i]["at"], "ReferenceLastUse", dict(local=l, projection=[])))
        if last:
            if len(last) != 1 or b.events[last[0]]["also_defines"] or b.site(last[0]) != b.site(i):
                return
            rows.append(("", f"This is the last direct use of the reference in {root}.",
                         f"Last direct use of {root}."))
        prefix = ("t" if cue else "T") + f"he immutable borrow of {place} ends "
        rows.append((cue, prefix + f"when {fn} returns.", prefix + f"on return from {fn}."))
        # Treat the complete start and return as a pair. A last-use
        # caption can only occur between them at the same receiver.
        positions = [lo, len(rows)-lo]
        cites = [(p.target, positions, positions) for p in (t, u)]
        claims.append((ids, cites, [c.result, *checked, *last]))
    if all(stream == [(r[0], r[j+1]) for r in rows] for j, stream in enumerate(t.words)):
        return claims


def proofs(b):
    """Yield checked issue, store, receiver, end and their citations together."""
    groups = defaultdict(list)
    for k in sorted(LEND):
        for i in b.kind[k]:
            p = b.events[i]["place"]
            if any(isinstance(step, dict) and "index" in step for step in p["projection"]):
                groups[p["local"], written_row(b, i)].append(i)
    for (l, row), issues in groups.items():
        if len(issues) < 2:
            continue
        calls = [receiver(b, i) for i in issues]
        if not all(calls) or len({x[2] for x in calls}) != len(issues):
            continue
        calls.sort(key=lambda x: x[0].written[0])
        if any(x[0].written[1] > y[0].written[0] or not path_to(b, x[0].result, y[3][0])
               for x, y in zip(calls, calls[1:])):
            continue
        claims = only(c for t in b.participants[l] if t.m.line == row and (c := captions(b, l, calls, t)))
        if claims:
            yield from claims


def indexed_receivers(b):
    # Loan issues and ends are separate obligations of the loan reader.
    for ids, cites, via in proofs(b):
        i, a, n, end = ids
        if all(not b.rows[k]["rule"] and not b.reasons[k] for k in (a, n)):
            b.record([a, n], cites, "checked indexed receiver supplied to its method",
                     via=[i, end, *via])
