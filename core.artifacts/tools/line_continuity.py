"""Follow each displayed line back to the paths in the graph.

Build the two ends of each interval from the independent list of graph
pieces. Follow every possible assignment to a piece, since one compiler
point can be used on several branches. Check that a single traversal
covers each whole mark. Also count the equal descriptions left at shared
screen coordinates and say whether the graph has a continuation there.
"""

from collections import Counter, defaultdict
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import gzip, json, os, sys
from xml.etree.ElementTree import fromstring


def row(body, slot, arm, a, b, at):
    return (body, slot, arm, a, b, json.dumps(at, sort_keys=True))


def graph(tables):
    index = defaultdict(set)
    for w in tables:
        for slot, _, pieces in w["joins"]:
            for i, (u, v, lane, _, _, _, _, spans) in enumerate(pieces):
                for j, (a, b, _, at, _) in enumerate(spans):
                    start = u if j == 0 else (i, j)
                    end = v if j + 1 == len(spans) else (i, j + 1)
                    index[row(w["body"], slot, lane > 0, a, b, at)].add((start, end))
    return index


def follow(index, body, arm, causes):
    paths = None
    for reason in causes:
        slot, at = reason["fact"]["Line"]
        a, b = reason["interval"]
        edges = index[row(body, slot, arm, a, b, at)]
        if paths is None:
            paths = edges
        else:
            paths = {
                (start, last)
                for start, mid in paths
                for first, last in edges
                if mid == first
            }
        if not paths:
            return set(), (slot, a, b, at, len(edges))
    return paths, None


def inspect(file):
    name = file.name[:-8]
    data = json.load(gzip.open(file))
    index = graph(data["checks"]["witnesses"])
    marks = data["checks"]["marks"]
    lookup = dict(marks["elements"])
    arriving, leaving = defaultdict(list), defaultdict(list)
    errors = []
    total = Counter(pages=1)
    details = []
    for el in fromstring(data["timeline_panel"]).iter():
        kind = el.get("data-rv-kind")
        if kind not in ("line", "branch_line"):
            continue
        mid = el.get("data-rv-id")
        m = marks["list"][lookup[mid]]
        [(body, g)] = m["reason"]["parts"]
        causes = g["causes"]
        arm = kind == "branch_line"
        paths, broken = follow(index, body, arm, causes)
        total["lines"] += 1
        total["intervals"] += len(causes)
        if broken is not None:
            errors.append((name, mid, "gap", broken))
        if len(paths) > 1:
            total["several traversals"] += 1
        if len(causes) > 1:
            # Simulate the deletion of the last interval's graph entry.
            last = causes[-1]
            s, at = last["fact"]["Line"]
            k = row(body, s, arm, *last["interval"], at)
            old = index[k]
            index[k] = set()
            if follow(index, body, arm, causes)[0]:
                errors.append((name, mid, "accepted deletion"))
            else:
                total["caught deleted interval"] += 1
            index[k] = old
        if not el.get("data-tooltip-text"):
            total["silent"] += 1
            continue
        [target] = [
            x.get("points").split() for x in el if "transparent" in x.get("style", "")
        ]
        styles = {x.get("class") for x in el if x.get("class")}
        if len(styles) > 1:
            total["mixed ink"] += 1
            if any(c["data"] != {"State": "Elsewhere"} for c in causes):
                errors.append((name, mid, "mixed ink outside wait"))
        key = (
            body,
            m["on"]["Column"]["hash"],
            el.get("data-tooltip-text"),
            json.dumps(m["state"], sort_keys=True),
        )
        arriving[key, target[-1]].append((mid, arm, {v for _, v in paths}))
        leaving[key, target[0]].append((mid, arm, {u for u, _ in paths}))
    for key, above in arriving.items():
        below = leaving.get(key, [])
        for ma, a, ends in above:
            for mb, b, starts in below:
                if ma == mb:
                    continue
                parallel = "branch and main" if a != b else "same kind"
                if ends.isdisjoint(starts):
                    case = "different graph ends"
                elif (
                    sum(a == t and not starts.isdisjoint(q) for _, t, q in above) > 1
                    or sum(b == t and not ends.isdisjoint(q) for _, t, q in below) > 1
                ):
                    case = "ambiguous"
                else:
                    case = "connected"
                total[parallel + "/" + case] += 1
                details.append(
                    (name, ma, mb, parallel, case, key[1], list(ends), list(starts))
                )
    return total, errors, details


if __name__ == "__main__":
    root, dest = map(Path, sys.argv[1:])
    dest.mkdir(parents=True, exist_ok=True)
    total, programs = Counter(), Counter()
    failed = []
    files = sorted((root / "pages").glob("*.json.gz"))
    with ProcessPoolExecutor(
        int(os.environ["STEVEDORE_THREADS"])
    ) as pool, gzip.GzipFile(dest / "continuity.jsonl.gz", "wb", mtime=0) as out:
        for stats, errors, examples in pool.map(inspect, files, chunksize=5):
            total.update(stats)
            programs.update(stats.keys())
            failed.extend(errors)
            for ex in examples:
                out.write((json.dumps(ex, ensure_ascii=False) + "\n").encode())
    result = {k: [total[k], programs[k]] for k in sorted(total)}
    print(root.name, result, len(failed), failed[:2])
    (dest / "continuity.json").write_text(
        json.dumps(dict(counts=result, errors=failed), indent=1, ensure_ascii=False)
        + "\n"
    )
    assert not failed and total["pages"] == len(files) > 0
