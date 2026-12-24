"""Compare each active stretch to raw incoming MIR edges of written gaps.

Reconstruct straight paths by traversing the degree-one nodes in both
directions. Work with the actual piece endpoints and the identities of
the edges left on them after contraction. No names or tooltip content.
"""

from collections import Counter, defaultdict
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import gzip, json, os, sys


def repeat_edges(edges):
    # Label returns to active ancestors in a depth-first traversal.
    # Their source and target are in different passes through a loop.
    out = defaultdict(list)
    for i, (a, b) in enumerate(edges):
        out[a].append((i, b))
    path = {0}
    seen = set()
    stack = [(0, iter(out[0]))]
    recurring = set()
    while stack:
        n, it = stack[-1]
        item = next(it, None)
        if item is None:
            stack.pop()
            path.remove(n)
            seen.add(n)
            continue
        e, t = item
        if t in path:
            recurring.add(e)
        elif t not in seen:
            path.add(t)
            stack.append((t, iter(out[t])))
    return recurring


def one(path):
    checks = json.load(gzip.open(path))["checks"]
    counts = Counter()
    cases = []
    for w in checks["witnesses"]:
        edges = w["edges"]
        incoming = defaultdict(set)
        outgoing = defaultdict(set)
        for e, (a, z) in enumerate(edges):
            incoming[z].add(e)
            outgoing[a].add(e)
        repeats = repeat_edges(edges)
        chains = {}

        def chain(e, allow_repeat=False):
            if (e, allow_repeat) not in chains:
                connected = set()
                todo = [e]
                while todo:
                    t = todo.pop()
                    if t in connected:
                        continue
                    connected.add(t)
                    for n in edges[t]:
                        if len(incoming[n]) == len(outgoing[n]) == 1:
                            sides = incoming[n] | outgoing[n]
                            if allow_repeat or not sides & repeats:
                                todo.extend(sides)
                for t in connected:
                    chains[t, allow_repeat] = connected
            return chains[e, allow_repeat]

        cuts = {}
        for id, (lo, hi, points, ways, extra) in enumerate(w["cuts"]):
            for r in range(lo, hi + 1):
                cuts[r] = id, points, set(ways), extra
        unstored = set(map(tuple, w["gap_table"].get("unstored", ())))
        retired = defaultdict(set)
        for s, _, _, _, stops, _, _ in w["gap_table"]["stops"]:
            for e, conflicts, carried in stops:
                retired[s].add(e)
        for s, e, live in w["gap_table"].get("idle", []):
            if live:
                counts["error live despite no further use"] += 1
            retired[s].add(e)
        for s, joins, paths in w["joins"]:
            spans = defaultdict(list)
            for leg, (a, z, l, x, y, es, via, parts) in enumerate(paths):
                for lo, hi, kind, at, values in parts:
                    if kind == "inside":
                        counts["inside"] += 1
                    for r in range(lo + 1, hi + 1):
                        if r not in cuts:
                            continue
                        raw = next(iter(at.values()))
                        n = (
                            edges[raw][1]
                            if "Along" in at
                            else raw[-1] if "Entering" in at else raw
                        )
                        spans[r].append((leg, kind, n, set(es), values))
            for r, legs in spans.items():
                id, points, ways, extra = cuts[r]

                def note(kind, n):
                    counts[kind] += 1
                    cases.append(
                        (
                            kind,
                            w["body"],
                            s,
                            r,
                            id,
                            n,
                            [(k, t, a, sorted(e), v) for k, t, a, e, v in legs],
                        )
                    )

                active = [leg for leg in legs if leg[1] == "here"]
                for k, t, a, e, values in active:
                    if a not in points:
                        note("error different entrance", a)
                    if not values[2]:
                        note("error absent storage", a)
                if not points:
                    counts["no entrance"] += 1
                    continue
                if len(points) > 1:
                    counts["several entrances"] += 1
                for n in points:
                    chosen = [k for k, t, a, e, v in active if a == n]
                    through = incoming[n] & ways
                    straight = through | set().union(
                        *(chain(e) for e in through - retired[s])
                    )
                    # Keep the original count before accounting for
                    # the end of an interval within a straight path.
                    unrestricted = set().union(*(chain(e) for e in through))
                    if straight != unrestricted and any(
                        es & unrestricted and not es & straight
                        for _, _, _, es, _ in legs
                    ):
                        note("path through a retired reference", n)
                    exact = [k for k, t, a, e, v in legs if e & through]
                    linear = [k for k, t, a, e, v in legs if e & straight]
                    if len(chosen) > 1:
                        note("error two active strokes", n)
                    if len(points) != 1:
                        if chosen and not set(chosen) & set(linear):
                            note("error off path", n)
                        elif not chosen and linear and (s, id, n) not in unstored:
                            note("missing on one way", n)
                            if all(
                                any(j == k and t == "here" for j, t, *_ in legs)
                                for k in linear
                            ):
                                note("one stroke with several possible entries", n)
                            else:
                                note("error unused matching stroke", n)
                        continue
                    counts["single position"] += 1
                    if chosen:
                        if (s, id, n) in unstored:
                            note("error state before storage", n)
                        if exact and chosen[0] not in exact:
                            note("error missed direct path", n)
                        if linear and chosen[0] not in linear:
                            note("error missed path", n)
                        if not linear and repeats:
                            including_next = set().union(
                                *(chain(e, True) for e in through - retired[s])
                            )
                            further = [
                                k for k, t, a, e, v in legs if e & including_next
                            ]
                            if further and chosen[0] not in further:
                                note("other pass", n)
                                if not (including_next & repeats):
                                    note("error no loop behind different pass", n)
                        kind = (
                            "direct"
                            if chosen[0] in exact
                            else "linear" if chosen[0] in linear else "sole"
                        )
                        counts["active " + kind] += 1
                        if kind == "linear":
                            note("carried past an instruction", n)
                    elif (s, id, n) in unstored:
                        counts["no storage"] += 1
                    elif linear:
                        note("missing direct" if exact else "missing linear", n)
                    else:
                        counts["unrelated ways waiting"] += 1
    return path.name[:-8], counts, cases


def main(folder, dest):
    files = sorted((folder / "pages").glob("*.json.gz"))
    issues = {}
    counts = Counter()
    programs = Counter()
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        for name, result, cases in pool.map(one, files, chunksize=7):
            counts.update(result)
            programs.update(result.keys())
            if cases:
                issues[name] = cases
    output = dict(
        pages=len(files), totals={k: [v, programs[k]] for k, v in counts.items()}
    )
    dest.mkdir(exist_ok=True, parents=True)
    (dest / "entrances.json").write_text(
        json.dumps(output, sort_keys=True, indent=2) + "\n"
    )
    (dest / "entrances.json.gz").write_bytes(
        gzip.compress(json.dumps(issues, sort_keys=True).encode(), mtime=0)
    )
    print(folder.name, output)
    if any(k.startswith("error") for k in counts):
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(
        max(
            main(Path(a), Path(b))
            for a, b in zip(sys.argv[1::2], sys.argv[2::2], strict=True)
        )
    )
