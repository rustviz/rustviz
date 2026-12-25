"""Measure visible reference brackets and the sections that own their hovers.

Use saved pages (pages.py --checks) before and after a geometry change.
Keep the exact stack of claims and the geometry of unrelated marks.
"""

from collections import Counter, defaultdict
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
from xml.etree import ElementTree as ET
from math import dist
import os, json, re, gzip, sys


def near(pt, leg):
    (x, y), (u, v) = leg
    dx, dy = u - x, v - y
    length = dx * dx + dy * dy
    t = 0 if length == 0 else ((pt[0] - x) * dx + (pt[1] - y) * dy) / length
    t = max(0, min(1, t))
    return dist(pt, (x + t * dx, y + t * dy)) < 1e-6


def follows(path, parts):
    # Concatenated sections must traverse precisely this path, stopping
    # at every corner. A diagonal shortcut has the right ends too.
    if not parts or not all(len(p) >= 2 for p in parts):
        return False
    if any(p[-1] != q[0] for p, q in zip(parts, parts[1:])):
        return False
    points = parts[0] + [v for p in parts[1:] for v in p[1:]]
    if points[0] != path[0] or points[-1] != path[-1]:
        return False
    if not all(p in points for p in path):
        return False
    for a, b in zip(points, points[1:]):
        if b[1] < a[1] or not any(
            near(a, leg) and near(b, leg) for leg in zip(path, path[1:])
        ):
            return False
    return True


def path(d):
    pts = []
    args = iter(d.split())
    for cmd in args:
        if cmd == "V":
            pts.append((pts[-1][0], float(next(args))))
        else:
            assert cmd in ["M", "L"], (cmd, d)
            pts.append((float(next(args)), float(next(args))))
    return pts


def read(text, label, tally, errors):
    groups = []
    marks = {}
    xml = ET.fromstring(text)
    for e in xml.iter():
        cls = e.get("class")
        if cls in ("staticref", "mutref") and e.get("d"):
            pts = path(e.get("d"))
            h = e.get("data-hash")
            assert (
                len(pts) == 4
                and h
                and pts[1][0] == pts[2][0]
                and pts[1][0] > max(pts[0][0], pts[3][0])
            ), (h, pts)
            groups.append((cls, h, pts, [], []))
            tally[label + " brackets"] += 1
        key = e.get("data-rv-id")
        if not key:
            continue
        kind = e.get("data-rv-kind")
        if kind != "bracket":
            marks[key] = (kind, ET.tostring(e))
            continue
        [hit] = list(e)
        cls, h, _, touch, ids = groups[-1]
        assert h == hit.get("data-hash") and "transparent" in hit.get("style", "")
        touch.append(path(hit.get("d")))
        ids.append((key, e.attrib, {k: v for k, v in hit.attrib.items() if k != "d"}))
        tally[label + " sections"] += 1
    for cls, h, pts, touch, ids in groups:
        if not follows(pts, touch):
            errors.append((label, "missed corner", h, pts, touch))
        # Break a shared endpoint and remove a bend.
        wrong = [p[:] for p in touch]
        if not wrong:
            continue
        i = 0 if len(wrong) < 2 else 1
        x, y = wrong[i][0]
        wrong[i][0] = (x + 2, y)
        if follows(pts, wrong):
            errors.append((label, "accepted offset", h))
        else:
            tally[label + " caught offset"] += 1
        if follows(pts, [[pts[0], pts[-1]]]):
            errors.append((label, "accepted shortcut", h))
        else:
            tally[label + " caught shortcut"] += 1
    return groups, marks


def trial(job):
    name, old, new = job
    a, b = (json.load(gzip.open(q)) for q in (old, new))
    errors = []
    stats = Counter(pages=1)
    changes = []
    for field in a.keys() | b.keys():
        if field != "timeline_panel" and a.get(field) != b.get(field):
            errors.append(("changed " + field,))
    if a["timeline_panel"] != b["timeline_panel"]:
        stats["changed page"] += 1
    first, ma = read(a["timeline_panel"], "prior", stats, errors)
    last, mb = read(b["timeline_panel"], "new", stats, errors)
    if ma.keys() != mb.keys():
        errors.append(("mark ids", list(ma.keys() ^ mb.keys())))
    for key in sorted(ma.keys() & mb.keys()):
        kind, old = ma[key]
        other, new = mb[key]
        if old != new:
            changes.append((key, kind))
            stats["changed " + kind] += 1
            if other != kind:
                errors.append(("kind", key))
    if len(first) != len(last):
        errors.append(("brackets", len(first), len(last)))
    for (k, h, old, a, ids), (j, g, new, b, now) in zip(first, last):
        if (k, h, old[0], old[-1], ids) != (j, g, new[0], new[-1], now):
            errors.append(("end or claim", h))
        if old == new:
            continue
        stats["reshaped"] += 1
        if a != b:
            stats["changed hit path"] += 1
        if new[1][1] > old[1][1] or new[2][1] < old[2][1] or new[1][0] != old[1][0]:
            errors.append(("reach", h))
        for which, i in [(0, 1), (-1, 2)]:
            if new[i] != old[i]:
                stats["new slants"] += 1
                if abs(new[i][1] - new[which][1]) > 30:
                    stats["beside inserted rows"] += 1
    return name, stats, errors, changes


if __name__ == "__main__":
    old, new, dest = map(Path, sys.argv[1:])
    files = lambda d: {f.name: f for f in (d / "pages").glob("*.json.gz")}
    a, b = files(old), files(new)
    assert a and a.keys() == b.keys()
    jobs = [(k[:-8], a[k], b[k]) for k in sorted(a)]
    t, u = Counter(), Counter()
    bad = []
    more = {}
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as work:
        for name, counts, err, changed in work.map(trial, jobs, chunksize=5):
            t.update(counts)
            u.update(counts.keys())
            if err:
                bad.append((name, err))
            if changed:
                more[name] = changed
    print(new.name, t, "pages", u, "errors", len(bad), str(bad[:1])[:148])
    (dest / "bracket-paths.json").write_text(
        json.dumps(
            dict(counts=t, pages=u, errors=bad, changed=more),
            ensure_ascii=False,
            indent=1,
        )
        + "\n"
    )
    assert not bad
