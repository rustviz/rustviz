"""Prove every merged return by searching backwards from every exit.

The roots come from HIR, the edges from borrow-checked MIR. Neither
the grouping nor the verdict of the product is input to this search.
"""

from collections import Counter, defaultdict
import json


def identity(value):
    return json.dumps(value, sort_keys=True, separators=(",", ":"))


def verified(w, operation, hits):
    gap, _, _, ps, edges = w["operations"][operation]
    start = set(w["cuts"][gap][2])
    inside = set(ps)
    if not start or not start <= inside:
        return False
    exits = set(inside)
    incoming = defaultdict(list)
    for a, b in w["edges"]:
        if a in inside:
            exits.discard(a)
            if b in inside:
                incoming[b].append(a)
    exits.update(w["edges"][e][0] for e in edges)
    q = [(n, 0) for n in exits]
    seen = set()
    found = set()
    arrivals = set()
    amounts = Counter(hits)
    while q:
        n, num = q.pop()
        if (n, num) in seen:
            continue
        seen.add((n, num))
        if n in amounts:
            found.add(n)
        num += amounts[n]
        if num > 1:
            return False
        if n in start:
            if num != 1:
                return False
            arrivals.add(n)
        q.extend((p, num) for p in incoming[n])
    return found == set(hits) and arrivals == start


def expressions(w, marks, note):
    innermost = {n: i for i, (_, _, _, ns, _) in enumerate(w["operations"]) for n in ns}
    groups = defaultdict(list)
    for slot, pins, _, _ in w["paths"]:
        if slot is not None:
            continue
        for r in pins:
            result = r["data"]["Event"]["what"]["Transfer"]["Result"]
            op = innermost.get(r["at"])
            if result["from"] == "Expression" and op is not None:
                groups[op].append(r)
    expected = {}
    for op, rs in groups.items():
        if len(rs) < 2:
            continue
        action = rs[0]["data"]["Event"]["what"]
        if any(
            r["data"]["Event"]["what"] != action
            or any(w["arms"][i]["lane"] for i in r["arms"])
            for r in rs
        ):
            continue
        pts = [r["at"] for r in rs]
        if not verified(w, op, pts):
            note("alternative return can be skipped or repeated", [op, pts])
            continue
        note("one return on every exit", [op, pts])
        for n in pts:
            if verified(w, op, [i for i in pts if i != n]) or verified(
                w, op, pts + [n]
            ):
                note("error untested return alternative", [op, pts, n])
            else:
                note("rejected missing and repeated result")
        expected[op] = {identity(r["fact"]): r for r in rs}
    found = {}
    for m in marks:
        if m["kind"] != "Arrow" or m["on"] != "Returned":
            continue
        for b, part in m["reason"]["parts"]:
            if b != w["body"]:
                continue
            rs = part["causes"]
            ids = {innermost.get(r["at"]) for r in rs}
            if len(ids) != 1 or not ids <= expected.keys():
                if len(rs) > 1:
                    note("error unproved combination of results", rs)
                continue
            (op,) = ids
            refs = expected[op]
            end = w["expression_ends"][op]

            def different(r):
                ref = refs.get(identity(r["fact"]))
                return (
                    not ref
                    or r["at"] != ref["at"]
                    or r.get("jump") is not None
                    or r["data"]["Event"]["what"] != ref["data"]["Event"]["what"]
                    or r.get("forks")
                    or r["row"] != end
                )

            if (
                len(rs) != len(refs)
                or set(map(lambda r: identity(r["fact"]), rs)) != refs.keys()
                or m["to"] != "Caller"
                or m["rows"] != [end, end]
                or any(different(r) for r in rs)
            ):
                note("error changed source or destination of result", [op, m, end])
            if op in found:
                note("error two receipts for one value", op)
            found[op] = end
    if found.keys() != expected.keys():
        note("error missing expression result", sorted(expected.keys() - found.keys()))
    return {
        identity(r["fact"]): w["expression_ends"][op]
        for op, refs in expected.items()
        for r in refs.values()
    }
