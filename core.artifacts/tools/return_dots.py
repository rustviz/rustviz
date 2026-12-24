"""Locate both actual SVG dots on returns at exits from a decision.

Link each end by its release, way, jump and column number. A line
running past a pin can have no vertex there. Test segment containment
in the final SVG, including the midline of silent hollow strokes.
"""

from collections import Counter, defaultdict
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import gzip, json, os, sys
import xml.etree.ElementTree as ET


def centers(group):
    paths = [p for p in group.iter() if p.tag.endswith("polyline")]

    def points(p):
        return [tuple(map(float, q.split(","))) for q in p.get("points").split()]

    i = 0
    while i < len(paths):
        p = paths[i]
        i += 1
        if p.get("class") == "hollow":
            assert paths[i].get("class") == "hollow"
            yield [
                ((x + a) / 2, (y + b) / 2)
                for (x, y), (a, b) in zip(points(p), points(paths[i]), strict=True)
            ]
            i += 1
        else:
            yield points(p)


def contains(line, x, y):
    for (a, b), (c, d) in zip(line, line[1:]):
        if not min(b, d) - 0.01 <= y <= max(b, d) + 0.01:
            continue
        if not min(a, c) - 0.01 <= x <= max(a, c) + 0.01:
            continue
        if abs((a - x) * (d - b) - (b - y) * (c - a)) < 0.01 * max(
            1, abs(d - b), abs(c - a)
        ):
            return True
    return False


def scan(page):
    doc = json.loads(gzip.decompress(page.read_bytes()))
    data = doc["checks"]
    marks = data["marks"]
    dots = defaultdict(list)
    returns = []
    for mid, i in marks["elements"]:
        m = marks["list"][i]
        if m["kind"] not in ["Arrow", "Dot"]:
            continue
        for body, group in m["reason"]["parts"]:
            for r in group["causes"]:
                if r.get("way") is None or "End" not in r["fact"]:
                    continue
                key = (body, r["fact"]["End"], r["way"], r.get("jump"))
                if m["kind"] == "Dot":
                    dots[key, m["on"]["Column"]["hash"]].append(mid)
                elif m["kind"] == "Arrow":
                    returns.append(
                        (mid, key, m["on"]["Column"]["hash"], m["to"]["Column"]["hash"])
                    )
    counts = Counter()
    events = []
    if not returns:
        return counts, events
    lines = defaultdict(list)
    coords = {}
    for el in ET.fromstring(doc["timeline_panel"]).iter():
        kind = el.get("data-rv-kind")
        who = el.get("data-rv-body"), el.get("data-rv-var")
        if kind in ["line", "branch_line"]:
            lines[who].extend(centers(el))
        if kind == "dot":
            c = next(p for p in el.iter() if p.tag.endswith("circle"))
            coords[el.get("data-rv-id")] = (who, float(c.get("cx")), float(c.get("cy")))
    for mid, key, holder, lender in returns:
        counts["returns"] += 1
        row = []
        for role, h in (("holder", holder), ("lender", lender)):
            ids = dots[key, h]
            if len(ids) != 1:
                counts[role + " linkage error"] += 1
                row.append(ids)
                continue
            name = ids[0]
            var, x, y = coords[name]
            local = lines[var]
            status = (
                "on stroke"
                if any(contains(line, x, y) for line in local)
                else "no strokes" if not local else "off stroke"
            )
            counts[role + " " + status] += 1
            row.append([name, x, y, status])
        if (
            all(len(ids) == 4 and isinstance(ids[1], float) for ids in row)
            and row[0][2] != row[1][2]
        ):
            counts["at different heights"] += 1
        events.append([key, mid, *row])
    return counts, events


def main(d):
    counts = Counter()
    entries = {}
    pages = sorted((d / "pages").glob("*.json.gz"))
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        for page, (c, records) in zip(
            pages, pool.map(scan, pages, chunksize=8), strict=True
        ):
            counts.update(c)
            if records:
                entries[page.name[:-8]] = records
    result = dict(files=len(pages), programs=len(entries), counts=counts)
    print(d.name, result, flush=True)
    (d / "return-dots.json").write_text(
        json.dumps(result, indent=2, sort_keys=True) + "\n"
    )
    (d / "return-dots.json.gz").write_bytes(
        gzip.compress(json.dumps(entries, sort_keys=True).encode(), mtime=0)
    )


if __name__ == "__main__":
    for folder in sys.argv[1:]:
        main(Path(folder))
