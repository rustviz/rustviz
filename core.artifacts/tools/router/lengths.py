"""Measure the actual length of each disputed shaft inside a 3.5 px band.

The old 17 samples and the 1 px scan both stay in the rule. Here use
an independent continuous calculation on the same pairs of segments.
"""

import gzip
import json
import math
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from check import inspect


def along(shaft, stroke, radius=3.5):
    """Clip the shaft to a rectangle with one half disk on each end."""
    (ax, ay), (bx, by) = shaft
    (cx, cy), (dx, dy) = stroke
    size = math.dist((ax, ay), (bx, by))
    length = math.dist((cx, cy), (dx, dy))
    if not length or not size:
        raise ValueError((shaft, stroke))
    # Longitudinal and transverse coordinates in the stroke's frame.
    ux, uy = (dx - cx) / length, (dy - cy) / length
    x, y = ((ax - cx) * ux + (ay - cy) * uy, (ay - cy) * ux - (ax - cx) * uy)
    vx = ((bx - ax) * ux + (by - ay) * uy) / size
    vy = ((by - ay) * ux - (bx - ax) * uy) / size
    angle = math.degrees(math.atan2(abs(vy), abs(vx)))
    intervals = []
    lo, hi = 0, size
    for z, v, a, b in ((x, vx, 0, length), (y, vy, -radius, radius)):
        if abs(v) < 1e-12:
            if z < a or z > b:
                hi = -1
                break
        else:
            p, q = sorted(((a - z) / v, (b - z) / v))
            lo, hi = max(lo, p), min(hi, q)
    if lo < hi:
        intervals.append((lo, hi))
    for end in (0, length):
        centre = (end - x) * vx - y * vy
        normal = (end - x) * vy + y * vx
        sq = radius * radius - normal * normal
        if sq <= 0:
            continue
        lo, hi = max(0, centre - math.sqrt(sq)), min(size, centre + math.sqrt(sq))
        if lo < hi:
            intervals.append((lo, hi))
    # Intersection with a convex set is an interval.
    actual = (
        max(h for l, h in intervals) - min(l for l, h in intervals) if intervals else 0
    )
    samples = sum(
        math.hypot(max(0, -u, u - length), v) < radius
        for i in range(17)
        for u, v in [(x + i / 16 * size * vx, y + i / 16 * size * vy)]
    )
    return dict(angle=angle, shaft=size, near=actual, sampled=samples * size / 16)


def analyze(binary, pages, evidence, output):
    assert along(((0, 0), (500, 0)), ((250, -20), (250, 20)))["near"] == 7
    assert along(((0, 0), (500, 0)), ((250, -20), (250, 20)))["sampled"] > 14
    assert along(((0, 0), (500, 0)), ((30, 0), (60, 0)))["near"] == 37
    names = {
        r["name"]
        for r in json.load(gzip.open(evidence))
        if any(k == "arrow-along-line" for k, *_ in r["issues"])
    }
    src = json.loads((pages / "sources.json").read_text())
    found = inspect((binary, pages, [(k, src[k]) for k in sorted(names)], False))
    examples = []
    for row in found:
        for rule, mark, message in row["issues"]:
            if rule != "arrow-along-line":
                continue
            spans = [
                dict(line=l, segments=[s, t], **along(s, t))
                for a, l, s, t in row["crossings"]
                if a == mark
            ]
            assert spans
            maximum = max(m["near"] for m in spans)
            examples.append(
                dict(
                    page=row["name"],
                    mark=mark,
                    message=message,
                    maximum=maximum,
                    pairs=spans,
                )
            )
    summary = dict(
        pages=len(names),
        findings=len(examples),
        longer_than_14=sum(e["maximum"] > 14 for e in examples),
        parallel_and_long=sum(
            any(m["angle"] < 20 and m["near"] > 14 for m in e["pairs"])
            for e in examples
        ),
        largest=max((e["maximum"] for e in examples), default=None),
    )
    print(summary)
    output.write_text(
        json.dumps(dict(summary=summary, examples=examples), indent=2, sort_keys=True)
        + "\n"
    )


if __name__ == "__main__":
    analyze(*map(Path, sys.argv[1:]))
