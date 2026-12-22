"""Check a split pair of rails on a return, using the actual lines and one native drop."""
import math


def plain(e):
    return not any(e.get(k) for k in (
        "transform", "opacity", "stroke", "stroke-width", "stroke-opacity",
        "stroke-dasharray", "display", "visibility", "clip-path", "mask"))


def rail(e, handle):
    """Read a single visible, uninterrupted side in panel coordinates."""
    if e.get("data-hash") != handle or e.tag.rsplit("}", 1)[-1] != "line" or e.get("class") != "hollow":
        return None
    if not plain(e):
        return None
    props = [pair.strip() for pair in e.get("style", "").split(";") if pair.strip()]
    if sorted(props) not in (["stroke-dasharray: none", "stroke-opacity: 1.0"],
                             ["pointer-events: none", "stroke-dasharray: none"]):
        return None
    try:
        xy = tuple(float(e.get(k)) for k in ("x1", "y1", "x2", "y2"))
    except (TypeError, ValueError):
        return None
    if all(map(math.isfinite, xy)) and xy[3] > xy[1]:
        return xy


def elbow(d, m, dot, cx, cy, radius):
    """A split return keeps its own vertical interval and both sides.

    Match endpoints on the same column. An arbitrary neighbour that
    happens to have a screen coordinate in common cannot complete it.
    """
    if (any(m.words) or m.column != m.binding.name or dot.binding != m.binding
            or not all(math.isfinite(x) for x in (cx, cy, radius)) or radius <= 0):
        return False
    terminals = [g for g in d.panel.iter() if g.get("data-rv-id") == dot.id]
    if (len(terminals) != 1 or not plain(terminals[0]) or terminals[0].get("style")
            or any(not plain(e) or e.get("style") for e in terminals[0].iter() if e.get("cx"))):
        return False
    starts = []
    candidates = []
    for t, e in d.strokes:
        if t.handle != m.handle or t.binding != m.binding or t.column != m.column:
            continue
        if t.role == m.role and t.lane == m.lane and t.line == t.end == m.line:
            if any(t.words):
                return False
            starts.append(rail(e, m.handle))
        if (t.role == "line" and not t.lane and t.line < m.line == t.end
                and plain(e) and not e.get("style") and all(t.words)):
            parts = [rail(q, m.handle) for q in e.iter() if q.tag.rsplit("}", 1)[-1] == "line"]
            if len(parts) == 2 and all(parts):
                candidates.append(parts)
    if len(starts) != 2 or not all(starts):
        return False
    (x, y, p, q), (u, v, a, b) = sorted(starts, key=lambda s: s[2])
    if not (p < cx < a and abs(p + a - 2 * cx) < .01
            and a - p < radius and abs(x + u - 2 * d.axes[m.handle]) < .01
            and 0 < abs(x - u) < radius and (x - u) * (p - a) > 0
            and abs(y - v) < radius and abs(q - b) < radius
            and (x - p) * (u - a) > 0 and max(q, b) < cy - radius):
        return False
    ends = {(p, q, p, cy), (a, b, a, cy)}
    return sum(set(pair) == ends for pair in candidates) == 1


def whole(reader, m, at):
    """Require the real, unconditional destructor of the same whole input."""
    local = m.binding.local
    place = {"local": local, "projection": []}
    var = reader.r["vars"][local]
    if not (var.get("arg") and var.get("needs_drop") and not var.get("copy_type")):
        return False
    cuts = [op for op in reader.ops[at]
            if op["k"] == "DropSite" and op["place"] == place]
    drops = [op for op in reader.r["runtime"]
             if op["place"] == place and op.get("at") == list(at) and not op["cleanup"]]
    if len(cuts) != 1 or len(drops) != 1:
        return False
    cut, drop = cuts[0], drops[0]
    return (cut["drop_live"] and cut["glue"] and not cut["absent"]
            and cut["arrivals"] and all(v["whole"] and not v["absent"] for v in cut["arrivals"])
            and drop["glue"] and drop["guard"] is None
            and reader.predict((str(local),), at, False) == "full")
