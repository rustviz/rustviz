"""Follow each earlier stroke through a proposed coalescing of pointer targets.

Run with INPUT NEW OUTPUT. INPUT and NEW are pages.py --checks archives.
The exported witnesses, intervals, origins, source pieces and captions
must match, apart from longer runs and the combined identity. Compare
the path vertices themselves as well as their marks. Account for each
old element exactly once even when marks are repeated.
"""

from pathlib import Path
from collections import Counter, defaultdict
from concurrent.futures import ProcessPoolExecutor
from xml.etree.ElementTree import fromstring
import os, sys, gzip, json
from math import dist

sys.path.insert(0, str(Path(__file__).parent))
from joined_lines import key, load, at


def ink(el):
    """Measure each drawn segment, including the arms entering a join.

    For hollow lines the two outlines meet at a new angle when a pair
    of pieces is joined. Their centre and the stroke style must stay put.
    """

    def coords(child):
        return [tuple(map(float, pt.split(","))) for pt in child.get("points").split()]

    painted = iter(e for e in el if "transparent" not in e.get("style", ""))
    for child in painted:
        assert child.tag.rsplit("}", 1)[-1] == "polyline"
        kind = child.get("class")
        shape = (child.get("data-hash"), kind, child.get("style"), el.get("opacity"))
        points = coords(child)
        assert len(points) > 1 and kind in ("solid", "part", "hollow", "lent")
        if kind == "hollow":
            other = next(painted)
            assert (
                other.get("data-hash"),
                other.get("class"),
                other.get("style"),
            ) == shape[:3]
            right = coords(other)
            assert len(points) == len(right)
            assert all(dist(p, q) >= 3.48 for p, q in zip(points, right))
            points = [
                ((x + u) / 2, (y + v) / 2) for (x, y), (u, v) in zip(points, right)
            ]
        for p, q in zip(points, points[1:]):
            yield shape, tuple(round(t, 2) for t in p + q)


def check(job):
    name, first, last = job
    a = load(first)
    b = load(last)
    counts = Counter(pages=1)
    errors = []
    joins = []

    def require(ok, why, *what):
        if not ok:
            errors.append([name, why, *what])

    for f in ("height", "code_panel"):
        require(a[f] == b[f], f)
    for f in a["checks"].keys() | b["checks"].keys():
        if f != "marks":
            require(a["checks"].get(f) == b["checks"].get(f), "changed table", f)

    def records(p, side):
        m = p["checks"]["marks"]
        ids = dict(m["elements"])
        others = Counter()
        targets = Counter()
        visible = Counter()
        witnesses = {w["body"]: w for w in p["checks"]["witnesses"]}
        strokes = []
        for el in fromstring(p["timeline_panel"]).iter():
            mid = el.get("data-rv-id")
            if not mid or mid not in ids:
                continue
            mark = m["list"][ids[mid]]
            kind = el.get("data-rv-kind")
            if kind not in ("line", "branch_line"):
                targets[key((mid, el.attrib))] += 1
                continue
            counts[side + " strokes"] += 1
            parts = list(ink(el))
            require(bool(parts), "no visible line", mid)
            visible.update(parts)
            counts[side + " visible segments"] += len(parts)
            [(body, g)] = mark["reason"]["parts"]
            causes = g["causes"]
            bounds = mark["rows"]
            begin = bounds[0]
            for c in causes:
                x, y = c["interval"]
                require(x == begin and x < y, "partition", mid, c["interval"], begin)
                begin = y
                at(witnesses[body], c)
                counts[side + " intervals"] += 1
                counts[side + " proofs"] += len(c.get("forks", []))
            require(begin == bounds[1], "incomplete", mid, begin, bounds)
            hits = [
                child.get("points").split()
                for child in el
                if child.get("points") and "transparent" in child.get("style", "")
            ]
            require(len(hits) <= 1, "hit count", mid, len(hits))
            if hits:
                counts[side + " hovers"] += 1
                require(
                    bool(el.get("data-tooltip-text"))
                    and len(p["claims"].get(mid, [])) == 1,
                    "one hover",
                    mid,
                )
            else:
                counts[side + " silent"] += 1
                require(
                    not el.get("data-tooltip-text") and not p["claims"].get(mid),
                    "silent",
                    mid,
                )
            claim = p["claims"].get(mid)
            detail = el.get("data-rv-details")
            attr = {
                k: v
                for k, v in el.attrib.items()
                if k
                not in [
                    "data-rv-id",
                    "data-rv-line",
                    "data-rv-line-end",
                    "data-rv-site",
                ]
            }
            base = {k: v for k, v in mark.items() if k not in ("reason", "rows")}
            strokes.append(
                (
                    mid,
                    key((body, base, claim, attr)),
                    list(map(key, causes)),
                    hits[0] if hits else [],
                )
            )
        lineids = {x[0] for x in strokes}
        for mid, num in m["elements"]:
            if mid not in lineids:
                others[key((mid, m["list"][num], p["claims"].get(mid)))] += 1
                counts[side + " other marks"] += 1
        require(len(lineids) == len(strokes), "repeated identity")
        return strokes, others, targets, visible

    xs, left, labels, old_ink = records(a, "before")
    ys, right, text, new_ink = records(b, "after")
    for first, second, why in [
        (left, right, "other marks"),
        (labels, text, "other captions"),
        (old_ink, new_ink, "changed ink"),
    ]:
        if first != second:
            require(
                False,
                why,
                str(list((first - second).items())[:1])[:350],
                str(list((second - first).items())[:1])[:350],
            )
    old = defaultdict(list)
    for mid, base, causes, line in xs:
        old[causes[0]].append((mid, base, causes, line))
    targets = {}
    for mid, base, causes, line in ys:
        n = 0
        points = []
        pieces = []
        prior = []
        while n < len(causes):
            opts = old.get(causes[n], [])

            def good(k):
                prev, c, seq, path = opts[k]
                return (
                    base == c
                    and seq == causes[n : n + len(seq)]
                    and bool(path) == bool(line)
                    and (
                        not path
                        or path
                        == line[
                            len(points)
                            - bool(points) : len(points)
                            - bool(points)
                            + len(path)
                        ]
                    )
                )

            k = next((k for k in range(len(opts)) if good(k)), None)
            if k is None:
                require(False, "no match", mid, n, [p for p, *_ in opts], len(points))
                break
            prev, _, chunk, path = opts.pop(k)
            n += len(chunk)
            pieces.append(prev)
            prior.append((prev, path))
            points.extend(path[1:] if points else path)
        require(points == line, "points", mid, points[:8], line[:8])
        if len(pieces) > 1:
            counts["combined"] += 1
            counts["consumed"] += len(pieces)
            joins.append((name, mid, pieces))
            if line:
                targets[mid] = prior
    for opts in old.values():
        for mid, *_ in opts:
            require(False, "unused", mid)
    return counts, errors, joins, targets


if __name__ == "__main__":
    old, new, out = map(Path, sys.argv[1:])
    old = {
        f.name: f
        for root in str(old).split(",")
        for f in (Path(root) / "pages").glob("*.json.gz")
    }
    jobs = [
        (f.name[:-8], old[f.name], f) for f in sorted((new / "pages").glob("*.json.gz"))
    ]
    assert jobs and (len(old) == len(jobs) or os.environ.get("SAMPLE"))
    out.mkdir(exist_ok=True, parents=True)
    counts = Counter()
    programs = Counter()
    joins = []
    errors = []
    targets = {}
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        for c, e, j, t in pool.map(check, jobs, chunksize=3):
            if t:
                targets[j[0][0]] = t
            counts.update(c)
            programs.update(c.keys())
            errors.extend(e)
            joins.extend(j)
    print(counts, "error counts", Counter(x[1] for x in errors))
    for error in errors[:3]:
        print(str(error)[:360])
    doc = dict(
        counts=counts, programs=programs, errors=errors, joins=joins, targets=targets
    )
    (out / "joined-hovers.json").write_text(
        json.dumps(doc, ensure_ascii=False, indent=1) + "\n"
    )
    assert not errors
