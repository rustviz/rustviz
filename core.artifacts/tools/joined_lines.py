"""Check all the intervals of each combined stroke against two prior builds.

python3 -IB core.artifacts/tools/joined_lines.py INDIVIDUAL JOINED INTERVALS OUT

All three input directories come from pages.py --checks. Compare raw data,
not page names, line IDs or order within a column. Validate against MIR
locations and CFG edges. Also check that the interval export itself left
both drawings and the underlying table alone.
"""

from collections import Counter, defaultdict
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import gzip, json, os, sys
from xml.etree.ElementTree import fromstring


def key(obj):
    return json.dumps(obj, sort_keys=True, separators=(",", ":"))


def load(file):
    with gzip.open(file) as stream:
        return json.load(stream)


def lines(page):
    marks = page["checks"]["marks"]
    ids = dict(marks["elements"])
    for el in fromstring(page["timeline_panel"]).iter():
        if el.get("data-rv-kind") not in ("line", "branch_line"):
            continue
        mid = el.get("data-rv-id")
        mark = marks["list"][ids[mid]]
        [(body, group)] = mark["reason"]["parts"]
        col = mark["on"]["Column"]
        assert col["body"] == body
        places = key((col["places"], col["label"]))
        hit = [
            c.get("points").split()
            for c in el
            if c.get("points") and "transparent" in c.get("style", "")
        ]
        assert len(hit) <= 1
        yield mid, body, col["hash"], places, mark, group["causes"], (
            hit[0] if hit else []
        )


def at(w, r):
    # Use block, statement index and, for a directed entrance, both
    # endpoints of the edge. Allocation order of columns can change.
    _, where = r["fact"]["Line"]
    pos = w["locations"]
    if "Before" in where:
        n = where["Before"]
        assert r["at"] == n
        return ("before", pos[n])
    if "Along" in where:
        i = where["Along"]
        a, b = w["edges"][i]
        return ("along", i, pos[a], pos[b])
    i, n = where["Entering"]
    assert n in w["cuts"][i][2]
    return ("entering", i, pos[n])


def check(args):
    original, joined, current = args
    name = current.name[:-8]
    old = load(original)
    new = load(current)
    counts = Counter()
    issues = []

    def report(category, mark, extra):
        counts[category] += 1
        issues.append((name, category, mark, extra))

    before = defaultdict(list)
    wanted = Counter()
    tables = {w["body"]: w for w in old["checks"]["witnesses"]}

    def identity(w, body, place, r, bounds, state):
        return key(
            (
                body,
                place,
                at(w, r),
                bounds,
                r["data"],
                r["arms"],
                r["at"],
                r.get("way"),
                r.get("jump"),
                state,
            )
        )

    for mid, body, h, place, m, cs, path in lines(old):
        [r] = cs
        before[identity(tables[body], body, place, r, m["rows"], m["state"])].append(
            (mid, path)
        )
        counts["old strokes"] += 1
    tables = {w["body"]: w for w in new["checks"]["witnesses"]}
    for body, cols, _ in new["checks"]["picture"]:
        for h, dots, inputs in cols:
            for f in inputs:
                wanted[body, h, key(f)] += 1
    covered = Counter()
    for mid, body, h, place, m, cs, path in lines(new):
        a, b = m["rows"]
        cursor = a
        repeated = Counter()
        points = []
        assert cs
        counts["current strokes"] += 1
        if len(cs) > 1:
            counts["combined"] += 1
        for r in cs:
            counts["original inputs"] += 1
            x, y = r["interval"]
            if x != cursor or y <= x or y > b:
                report("error partition", mid, [x, y, cursor, a, b])
            cursor = y
            if r["data"] != cs[0]["data"]:
                report("error state changes", mid, [cs[0], r])
            f = key(r["fact"])
            repeated[f] += 1
            covered[body, h, f] += 1
            k = identity(tables[body], body, place, r, [x, y], m["state"])
            if not before[k]:
                report("error changed input", mid, k)
                continue
            index = next(
                (
                    j
                    for j, (_, p) in enumerate(before[k])
                    if p
                    and len(points) - bool(points) < len(path)
                    and path[len(points) - bool(points)] == p[0]
                ),
                0,
            )
            old_id, one = before[k].pop(index)
            if not one:
                continue
            if points and points[-1] != one[0]:
                report("error interrupted", mid, [points, one, old_id])
            points.extend(one[1:] if points else one)
        if cursor != b:
            report("error uncovered end", mid, [cursor, a, b])
        if points != path:
            report("error geometry", mid, [points, path])
        if len(cs) > 1 and len(new["claims"].get(mid, [])) != 1:
            report("error claim count", mid, cs)
        for f, n in repeated.items():
            if n > 1:
                same = [c for c in cs if key(c["fact"]) == f]
                for c in same[1:]:
                    report(
                        "another segment at the same position",
                        mid,
                        [f, at(tables[body], c), [r["interval"] for r in same]],
                    )
        for r in cs:
            del r["interval"]
    if wanted != covered:
        report("error inventory", None, [str(wanted - covered), str(covered - wanted)])
    for k, v in before.items():
        if v:
            report("error lost", None, [k, v])
    # We have removed the interval property from every exported cause.
    # Require byte-identical panels and the same entire parsed record.
    raw = load(joined)
    if raw != new:
        report(
            "error besides intervals",
            None,
            [k for k in raw.keys() | new.keys() if raw.get(k) != new.get(k)],
        )
    else:
        counts["same page apart from intervals"] += 1
    return counts, issues


if __name__ == "__main__":
    a, b, c, d = map(Path, sys.argv[1:])
    groups = [{p.name: p for p in (q / "pages").glob("*.json.gz")} for q in [a, b, c]]
    files = set(groups[0])
    assert files and all(set(g) == files for g in groups)
    tasks = [tuple(g[f] for g in groups) for f in sorted(files)]
    total = Counter()
    programs = Counter()
    with ProcessPoolExecutor(
        int(os.environ["STEVEDORE_THREADS"])
    ) as pool, gzip.GzipFile(d / "joined-lines.jsonl.gz", "wb", mtime=0) as out:
        for counts, issues in pool.map(check, tasks, chunksize=3):
            total += counts
            programs.update(counts.keys())
            for row in issues:
                out.write((json.dumps(row, ensure_ascii=False) + "\n").encode())
    stats = {k: [n, programs[k]] for k, n in total.items()}
    print(a.name, b.name, c.name, stats)
    (d / "joined-lines.json").write_text(json.dumps(stats, indent=2) + "\n")
    if any(k.startswith("error") for k in stats):
        sys.exit(1)
