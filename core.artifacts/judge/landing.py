"""Check a branch release from the two *drawn* ends of an arrow.

The mark's own line is the origin. Read the actual target row from
the tip and the unique receiving circle in the SVG. No site number,
text, event or link from the ledger participates in finding either dot.
"""

from collections import defaultdict
from math import dist
import re
import xml.etree.ElementTree as ET
import arm

title = "return across rows"


def positions(svg):
    groups = defaultdict(list)
    arrows = defaultdict(list)
    for el in ET.fromstring(svg).iter():
        kind = el.get("data-rv-kind")
        if kind == "dot" and el.tag.endswith("circle"):
            groups[el.get("data-rv-body"), el.get("data-rv-var")].append(
                (
                    int(el.get("data-rv-line")),
                    float(el.get("r")),
                    float(el.get("cx")),
                    float(el.get("cy")),
                )
            )
        elif kind == "arrow":
            arrows[el.get("data-rv-id").replace(chr(57344), "")].append(el)

    def near(key, point):
        candidates = [
            (line, x, y)
            for line, r, x, y in groups[key]
            if abs(dist(point, (x, y)) - r) < 1
        ]
        if len(candidates) == 1:
            return candidates[0]

    locations = {}
    for mid, entries in arrows.items():
        if len(entries) != 1:
            continue
        el = entries[0]
        body = el.get("data-rv-body")
        source, target = el.get("data-rv-var"), el.get("data-rv-to")
        if mid.split("@L")[0] != source + ">" + target:
            continue
        head = [
            a
            for a in el
            if a.get("class") == "arrow-head" and a.tag.endswith("polygon")
        ]
        shaft = [
            a for a in el if a.get("class") == "arrow-shaft" and a.tag.endswith("path")
        ]
        if len(head) != 1 or len(shaft) != 1:
            continue
        pts = head[0].get("points", "").split()
        move = re.match(r"^M\s+([-\d.]+)\s+([-\d.]+)\s", shaft[0].get("d", ""))
        if len(pts) != 3 or not move:
            continue
        start = near((body, source), tuple(map(float, move.groups())))
        end = near((body, target), tuple(map(float, pts[1].split(","))))
        if start and end and start[0] < end[0] and start[2] < end[2]:
            locations[mid] = (start, end)
    return locations


def prove(x):
    if (
        x.group != "release of a loan"
        or not x.arrow()
        or x.tag != "BorrowEnds"
        or not x.value.get("branch")
        or not x.landing
    ):
        return
    start, end = x.landing
    if start[0] != x.row or end[0] <= start[0]:
        return
    # The word "here" on the arrow and the branch-specific explanation
    # belong at the end of the line. The holder at the top has its own
    # claim, checked separately by choice.py.
    proof = arm.prove(x.change(rows=[end[0], end[0]]))
    if not proof or not proof["holder"]:
        return
    a, t = proof["edge"]
    if not x.b.span(a)[0] <= start[0] <= x.b.span(a)[1]:
        return
    _, links = arm.living(x.b, proof["loan"])
    alive = [u for u in arm.forks(x.b, a) if u != t and (a, u) in links]
    if not alive or not x.b.code(a).strip():
        return
    return dict(proof, origin=start, target=end, continues=alive)


def plant(x, proof):
    yield from arm.plant(x, proof)
    yield "no arrowhead", x.change(landing=None)
    a, z = x.landing
    yield "different origin", x.change(landing=((0, *a[1:]), z))
    yield "same row", x.change(landing=(a, (a[0], *z[1:])))
    yield "wrong destination row", x.change(landing=(a, (10**9, *z[1:])))
