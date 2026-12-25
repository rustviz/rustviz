"""Compare the full lengths of line segments and the transparent pointer paths.

The expected path comes only from visible ink. Use an optional second
drawing to verify that only transparent paths changed. Output fits the
RV_JOINED input of hover_pieces.mjs, one probe across the middle half of each formerly missing arm.
"""
from collections import Counter
from concurrent.futures import ProcessPoolExecutor
from math import hypot
from pathlib import Path
from xml.etree.ElementTree import fromstring
import json
import os
import re
import sys

sys.path.insert(0, str(Path(__file__).parent))
from joined_hovers import ink, load


def covers(seg, path):
    """Project all collinear pieces on the segment and check their union."""
    x, y, u, v = seg
    dx, dy = u - x, v - y
    length = hypot(dx, dy)
    if not length:
        return True
    dx, dy = dx / length, dy / length
    spans = []
    for a, b, c, d in path:
        a, b, c, d = a - x, b - y, c - x, d - y
        if max(abs(dx * b - dy * a), abs(dx * d - dy * c)) > 0.02:
            continue
        spans.append(sorted([dx * a + dy * b, dx * c + dy * d]))
    pos = 0
    for start, end in sorted(spans):
        if start > pos + 0.02:
            break
        pos = max(pos, end)
    return pos >= length - 0.02


def compare(file, after):
    page = load(file)
    svg = page["timeline_panel"]
    if after:
        changed = load(after / file.name)
        for k in ("claims", "checks", "code_panel"):
            assert page[k] == changed[k], (file.name, k)
        actual = changed["timeline_panel"]
        target = r'<polyline points="[^"]+" style="fill: none; stroke: transparent; stroke-width: 7px; pointer-events: stroke;"/>'
        assert re.sub(target, "", svg) == re.sub(target, "", actual), file.name
        if actual != svg:
            yield "changed", None, None
        svg = actual
    for el in fromstring(svg).iter():
        if el.get("data-rv-kind") not in ("line", "branch_line"):
            continue
        mid = el.get("data-rv-id")
        paths = [c for c in el if "transparent" in c.get("style", "")]
        assert len(paths) == int(el.get("class") == "tooltip-trigger"), (file.name, mid)
        assert len(paths) == int(bool(el.get("data-rv-details")))
        visible = list(ink(el))
        if not paths:
            yield "silent", mid, None
            continue
        yield "interactive", mid, None
        path, = paths
        assert path.get("style") == "fill: none; stroke: transparent; stroke-width: 7px; pointer-events: stroke;"
        points = [tuple(map(float, pt.split(","))) for pt in path.get("points").split()]
        line = [p + q for p, q in zip(points, points[1:])]
        assert visible and line
        for style, s in visible:
            yield "visible", mid, None
            if not covers(s, line):
                yield "uncovered " + style[1], mid, s
        for s in line:
            yield "pointer", mid, None
            if not covers(s, (v for _, v in visible)):
                yield "extra", mid, s


def check(job):
    file, after = job
    return file.name[:-8], list(compare(file, after))


def run(before, dest, after=None):
    original = sorted((before / "pages").glob("*.json.gz"))
    assert len(original) == len(json.loads((before / "sources.json").read_text()))
    if after:
        assert [f.name for f in original] == sorted(f.name for f in (after / "pages").glob("*.json.gz"))
    jobs = ((f, after and after / "pages") for f in original)
    counts = Counter()
    errors = []
    targets = {}
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        for name, rows in pool.map(check, jobs, chunksize=8):
            counts["pages"] += 1
            for kind, mid, seg in rows:
                counts[kind] += 1
                if seg is not None:
                    errors.append([name, mid, kind, *seg])
                    x, y, u, v = seg
                    # Exclude hits near the dot and near the main line.
                    path = [
                        f"{(1-t)*x+t*u},{(1-t)*y+t*v}" for t in (0.25, 0.75)
                    ]
                    targets.setdefault(name, {}).setdefault(mid, []).append([kind, path])
    counts["affected pages"] = len(targets)
    counts["affected lines"] = sum(len(v) for v in targets.values())
    dest.write_text(json.dumps(dict(counts=counts, errors=errors, targets=targets), indent=2) + "\n")
    print(counts)
    assert not errors


if __name__ == "__main__":
    run(*map(Path, sys.argv[1:]))
