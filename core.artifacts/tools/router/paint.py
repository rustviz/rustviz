"""Check the identity and ink of each timeline and source element.

This check does not consult the router or its tests. The mark list and
the two SVGs have to agree even when both layouts lose the same arrow.
A group with an id but no drawn shaft or arrowhead is an error too.
"""

import argparse
import collections
import gzip
import json
import math
import os
import re
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
from xml.etree import ElementTree as ET

KINDS = dict(
    Arrow="arrow",
    Function="fn",
    Call="call",
    Dot="dot",
    Bracket="bracket",
    Header="header",
    CodeLine="code_line",
    Frame="closure_frame",
)
NUMBER = re.compile(r"[-+]?(?:[0-9]+(?:\.[0-9]*)?|\.[0-9]+)(?:[eE][-+]?[0-9]+)?")


def kind(t):
    if isinstance(t, dict):
        if "Line" in t:
            return "branch_line" if t["Line"]["beside"] else "line"
        if "CodeWord" in t:
            return None
        raise ValueError(t)
    return KINDS[t]


def points(e):
    xs = [float(n) for n in NUMBER.findall(e.get("points", ""))]
    assert all(map(math.isfinite, xs))
    return list(zip(xs[::2], xs[1::2], strict=True))


def shaft(e):
    if e.tag.endswith("polyline"):
        return len(set(points(e))) >= 2
    if not e.tag.endswith("path"):
        return False
    # RustViz uses absolute M, L and circular A instructions.
    p = []
    for op, args in re.findall(r"([A-Za-z])([^A-Za-z]*)", e.get("d", "")):
        vs = [float(n) for n in NUMBER.findall(args)]
        if op not in {"M", "L", "A"} or len(vs) != (7 if op == "A" else 2):
            return False
        if not all(map(math.isfinite, vs)):
            return False
        p.append(tuple(vs[-2:]))
    return len(set(p)) >= 2


def head(e):
    if not e.tag.endswith("polygon"):
        return False
    pts = points(e)
    if len(pts) != 3:
        return False
    a, b, c = pts
    return abs((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])) > 0.01


def visible(element):
    if (
        element.get("visibility") == "hidden"
        or element.get("display") == "none"
        or element.get("opacity") == "0"
    ):
        return
    yield element
    for child in element:
        yield from visible(child)


def sound(element):
    shaft_count = head_count = 0
    for child in visible(element):
        cls = child.get("class", "").split()
        if "arrow-shaft" in cls:
            if not shaft(child):
                return False
            shaft_count += 1
        if "arrow-head" in cls:
            if not head(child):
                return False
            head_count += 1
    return shaft_count > 0 and head_count > 0


def compare(want, seen):
    return dict(
        missing=list((want - seen).elements()),
        unexpected=list((seen - want).elements()),
    )


def check(path):
    data = json.load(gzip.open(path))
    marks = data["checks"]["marks"]
    planned = list(map(lambda q: kind(q["kind"]), marks["list"]))
    idx = collections.Counter(i for name, i in marks["elements"])
    want = collections.Counter((name, planned[i]) for name, i in marks["elements"])
    seen = collections.Counter()
    stats = collections.Counter(pages=1)
    issues = []
    for i, t in enumerate(planned):
        if t is not None:
            stats["listed " + t] += 1
            if not idx[i]:
                issues.append(["unindexed", i, t])
        else:
            stats["source tokens"] += 1
    tested_arrow = False
    for panel in ("timeline_panel", "code_panel"):
        xml = ET.fromstring(data[panel])
        links = {"#" + q.get("id") for q in xml.iter() if q.get("id")}
        for e in xml.iter():
            name = e.get("data-rv-id")
            t = e.get("data-rv-kind")
            if not name and not t:
                continue
            seen[name, t] += 1
            if not name or not t or (t == "code_line") != (panel == "code_panel"):
                issues.append(["bad panel or id", name, t, panel])
                continue
            stats["painted " + t] += 1
            if t == "arrow":
                if not sound(e):
                    issues.append(
                        ["blank arrow", name, ET.tostring(e, encoding="unicode")]
                    )
                if not tested_arrow:
                    tested_arrow = True
                    for cls in ["arrow-shaft", "arrow-head", "arrow-group"]:
                        ns = (
                            [e]
                            if cls == "arrow-group"
                            else [
                                n for n in e.iter() if cls in n.get("class", "").split()
                            ]
                        )
                        for n in ns:
                            n.set("visibility", "hidden")
                        if sound(e):
                            issues.append(["missed hidden " + cls, name])
                        else:
                            stats["detected hidden " + cls] += 1
                        for n in ns:
                            n.attrib.pop("visibility")
            elif t == "fn" and not "".join(e.itertext()).strip():
                issues.append(["empty sign", name])
            elif t == "call":
                href = e.get("{http://www.w3.org/1999/xlink}href", e.get("href"))
                if href not in links:
                    issues.append(["broken sign", name, href])
    diff = compare(want, seen)
    for key, ids in diff.items():
        if ids:
            issues.append([key, ids])
    if not diff["missing"] and not diff["unexpected"]:
        for k in set(t for _, t in seen):
            mid = next(m for m in seen if m[1] == k)
            seen[mid] -= 1
            if compare(want, seen)["missing"] == [mid]:
                stats["caught omitted " + k] += 1
            else:
                issues.append(["missed deletion", mid])
            seen[mid] += 1
    return path.name[:-8], stats, issues


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("root", type=Path)
    p.add_argument("out", type=Path)
    a = p.parse_args()
    files = sorted((a.root / "pages").glob("*.json.gz"))
    summary = json.loads((a.root / "summary.json").read_text())
    assert len(files) == summary["statuses"]["ok"]
    if len(files) != summary["programs"]:
        confirmed = json.loads((a.root / "compiled.json").read_text())
        assert not confirmed["failures"] and confirmed["drawn"] == len(files)
    errors = []
    totals = collections.Counter()
    programs = collections.Counter()
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as workers:
        for name, stats, issues in workers.map(check, files, chunksize=4):
            totals.update(stats)
            programs.update(stats.keys())
            if issues:
                errors.append([name, issues])
    data = dict(
        counts={k: [totals[k], programs[k]] for k in sorted(totals)},
        rejected=len(errors),
        examples=errors[:6],
    )
    print(
        a.root.name,
        totals["pages"],
        totals["painted arrow"],
        len(errors),
        collections.Counter(x[0] for _, items in errors for x in items),
    )
    a.out.mkdir(parents=True, exist_ok=True)
    (a.out / "paint.json").write_text(json.dumps(data, indent=2) + "\n")
    (a.out / "paint.json.gz").write_bytes(
        gzip.compress(json.dumps(errors).encode(), mtime=0)
    )
    assert files and not errors


if __name__ == "__main__":
    main()
