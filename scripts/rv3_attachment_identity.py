"""Join final SVG elements to their full record sequences by position.

This is an integrity check. It cannot say whether the records are true.
In particular, the path checks must use MIR, HIR and compiled edits too.
"""

from collections import defaultdict
from html import escape
import re


def stroke(n, source_row):
    """The element id encodes the painted interval. Stroke handles carry
    the original model positions. Bevels connect two pieces and may have
    no lane of their own. In that case use the first piece for the rows.
    """
    mark = n.get("data-rv-id", "")
    m = re.search(r"@L(\d+)(?:-(\d+))?:(branch_line|line):", mark)
    if not m:
        return
    row = n.get("data-rv-line")
    end = n.get("data-rv-line-end", row)
    if (row, end, n.get("data-rv-kind")) != (m[1], m[2] or m[1], m[3]):
        return "interval", [m.groups(), row, end]
    tokens = [v for v in n.get("data-rv-mark", "").split() if v.startswith("k=stroke;")]
    if not tokens:
        return
    handle = dict(piece.split("=", 1) for piece in tokens[0].split(";") if "=" in piece)
    lane = n.get("data-rv-leg")
    if lane is not None or not n.get("data-rv-part", "").startswith("bevel"):
        if handle.get("g") != (lane or ""):
            return "leg", [handle.get("g"), lane]
    actual = tuple(int(z) for z in (row, end))
    physical = tuple(source_row.get(z, z) for z in actual)
    model = tuple(int(handle.get(k, -1)) for k in ("r", "e"))
    if model not in (physical, actual):
        return "handle rows", [model, actual, physical]


def compare(n, lines):
    ids = []
    total = [0, 0]
    for r in lines:
        if (r["mark"], r["role"]) != (n.get("data-rv-id"), n.get("data-rv-kind")):
            return "position", [r["mark"], r["role"]]
        spans = []
        for i, (style, key) in enumerate([("explain", "range"), ("brief", "brief_range")]):
            start = total[i] + int(bool(ids))
            end = start + len(r[style].encode())
            if not r[style].strip() or r[key] != [start, end]:
                return "record range", [r["id"], style, r[key], start, end]
            spans.append(f"{start}-{end}")
            total[i] = end
        ids.append(f"{r['id']}:{spans[0]}:{spans[1]}")
    if n.get("data-rv-proofs") != " ".join(ids):
        return "proof ranges", [n.get("data-rv-proofs"), ids]
    if n.get("data-rv-before") != lines[0].get("before_dot"):
        return "relative order", [n.get("data-rv-before"), lines[0].get("before_dot")]
    for field, attr in [("explain", "text"), ("brief", "brief")]:
        expected = " ".join(r[field] for r in lines)
        # XML already decoded. The viewer will decode this HTML once.
        encoded = escape(expected, quote=False).replace('"', "&quot;")
        shown = n.get("data-tooltip-" + attr)
        if shown != encoded:
            return "full " + field, [shown, encoded]


def inspect(name, svg, records, source_row, out, stats):
    """Visit even marks with no proof id, and vice versa."""
    by_node = defaultdict(list)
    for r in records:
        if r["panel"] == "timeline":
            by_node[r["node"]].append(r)

    def issue(mark, reason, lines):
        code, detail = reason
        stats["attachment " + code] += 1
        out.append(dict(file=name, mark=mark, proof=[r["id"] for r in lines],
                        issue="attachment " + code, reason=detail))

    for i, n in enumerate(svg.iter()):
        lines = by_node.pop(i, [])
        mark = n.get("data-rv-id")
        if not lines:
            if (any(n.get(k) is not None for k in ("data-tooltip-text", "data-tooltip-brief",
                                                    "data-rv-proofs", "data-rv-before"))
                    or {"tooltip-trigger", "fn-trigger"}.intersection(n.get("class", "").split())):
                issue(mark, ("unproved element", i), [])
            continue
        stats["complete targets"] += 1
        stats["complete records"] += len(lines)
        if reason := compare(n, lines):
            issue(mark, reason, lines)
        if n.get("data-rv-kind") in ("line", "branch_line"):
            stats["stroke identities"] += 1
            if reason := stroke(n, source_row):
                issue(mark, reason, lines)
    for i, lines in by_node.items():
        issue(lines[0]["mark"], ("missing element", i), lines)
