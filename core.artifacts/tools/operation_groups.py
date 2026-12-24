"""Measure grouping independently of which rows the events fell on.

A candidate is a set of instructions returning the same freshly
computed result to the caller in one written operation. Count them
on all ways to an exit of that operation in the dumped compiler graph.
An exit with zero or two occurrences disproves the one-receipt rule.
Do the same for the two sets of operand reads as controls.
"""

from collections import Counter, defaultdict, deque
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import os, sys, json, gzip


def count_paths(w, op, points):
    first, _, _, nodes, ends = w["operations"][op]
    inside = set(nodes)
    entry = set(w["cuts"][first][2])
    if not entry or not entry <= inside:
        return []
    hits = Counter(points)
    after = defaultdict(list)
    for i, (a, b) in enumerate(w["edges"]):
        if a in inside:
            after[a].append((b, i))
    seen = set()
    result = set()
    q = deque((n, 0) for n in entry)
    while q:
        n, before = q.popleft()
        v = min(2, before + hits[n])
        if (n, v) in seen:
            continue
        seen.add((n, v))
        if not after[n]:
            result.add(v)
        for nxt, edge in after[n]:
            if nxt not in inside:
                assert edge in ends
                result.add(v)
            else:
                q.append((nxt, v))
    return sorted(result)


def examine(page):
    name = page.name[:-8]
    totals = Counter()
    notes = []
    for w in json.load(gzip.open(page))["checks"]["witnesses"]:
        # The innermost written operation is the last in pre-order.
        region = {
            n: i for i, (_, _, _, nodes, _) in enumerate(w["operations"]) for n in nodes
        }
        for s, pins, groups, roles in w["paths"]:
            rows = defaultdict(set)
            why = defaultdict(set)
            results = defaultdict(set)
            reads = defaultdict(set)
            for row, steps in groups:
                for n, j, ins, ex, ids in steps:
                    for pin in ids:
                        p = pins[pin]
                        v = p["at"]
                        action = p["data"].get("Event", {}).get("what")
                        if not action:
                            continue
                        totals["visits"] += 1
                        if p.get("way") != None:
                            totals["edge"] += 1
                        if j != None:
                            totals["jump exit"] += 1
                        site = j if j != None else v
                        op = region.get(site)
                        if op is None:
                            totals["outside evaluated statement"] += 1
                            continue
                        rows[op].add(row)
                        why[op].add(json.dumps(p["fact"], sort_keys=True))
                        if s is None:
                            receipt = action["Transfer"]["Result"]
                            if receipt["from"] == "Expression":
                                key = (
                                    op,
                                    receipt["method"],
                                    json.dumps(receipt["to"], sort_keys=True),
                                )
                                results[key].add(v)
                        if "Inspect" in action:
                            reads[op].add(v)
            for op, seen in rows.items():
                totals["operation and column"] += 1
                if len(seen) > 1:
                    totals["more than one row"] += 1
                    if len(why[op]) > 1:
                        totals["different events on multiple rows"] += 1
            for (op, method, value), points in results.items():
                if len(points) < 2:
                    continue
                counts = count_paths(w, op, points)
                totals["repeated expression result"] += 1
                totals["visits on each exit " + str(counts)] += 1
                proof = dict(
                    body=w["body"],
                    op=op,
                    points=sorted(points),
                    rows=sorted(rows[op]),
                    target=json.loads(value),
                    counts=counts,
                )
                if counts == [1]:
                    totals[
                        (
                            "exactly one on multiple rows"
                            if len(rows[op]) > 1
                            else "exactly one on one row"
                        )
                    ] += 1
                    for p in points:
                        less = count_paths(w, op, points - {p})
                        more = count_paths(w, op, [*points, p])
                        if 0 not in less or 2 not in more:
                            totals["no witness of extra arm"] += 1
                        else:
                            totals["rejected missing and doubled"] += 1
                notes.append(proof)
            if name.startswith("p3_3_"):
                for op, ps in reads.items():
                    notes.append(
                        dict(
                            slot=s,
                            op=op,
                            read=sorted(ps),
                            counts=count_paths(w, op, ps),
                        )
                    )
    return name, totals, notes


def measure(root, out):
    pages = sorted((root / "pages").glob("*.json.gz"))
    stats = Counter()
    files = Counter()
    saved = {}
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        for name, t, n in pool.map(examine, pages, chunksize=6):
            stats.update(t)
            files.update(t.keys())
            if n:
                saved[name] = n
    summary = {k: [v, files[k]] for k, v in stats.items()}
    print(root.name, len(pages), summary, flush=True)
    out.mkdir(exist_ok=True, parents=True)
    (out / "operation-groups.json").write_text(
        json.dumps(dict(pages=len(pages), counts=summary, programs=saved), indent=2)
        + "\n"
    )


if __name__ == "__main__":
    paths = iter(map(Path, sys.argv[1:]))
    for root, out in zip(paths, paths, strict=True):
        measure(root, out)
