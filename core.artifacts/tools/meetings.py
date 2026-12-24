"""Check clickable dots and ends of branch strokes in the emitted SVG.

Read centers from both ordinary and notched dots. For a hollow line
take the center path (used for hit testing), not one of its outlines.
A join can be drawn without a dot. At a level where the column
does have a dot, a side path ending beside it needs a continuation.
"""

from collections import Counter, defaultdict
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import gzip, json, os, sys
import xml.etree.ElementTree as ET


def scan(path):
    panel = json.load(gzip.open(path))["timeline_panel"]
    dots = defaultdict(list)
    lines = []
    starts = set()
    counts = Counter()
    examples = []
    for el in ET.fromstring(panel).iter():
        k = el.get("data-rv-kind")
        if k not in ["dot", "branch_line", "line"]:
            continue
        mid = el.get("data-rv-id")
        key = (el.get("data-rv-body"), el.get("data-rv-var"))
        if k == "dot":
            c = next((p for p in el.iter() if p.tag.endswith("circle")), None)
            if c is None:
                examples.append(("missing center", mid))
                continue
            x, y = float(c.get("cx")), float(c.get("cy"))
            counts[k] += 1
            dots[key, y].append((x, mid, el.get("data-tooltip-text")))
        else:
            paths = [p for p in el.iter() if p.tag.endswith("polyline")]
            if not paths:
                examples.append(("missing line", mid))
                continue

            # A stroke with no hover has no wide hit path.
            # Take the midpoint of its two actual outlines instead.
            def points(poly):
                return [
                    tuple(map(float, p.split(","))) for p in poly.get("points").split()
                ]

            pts = points(paths[-1])
            if len(paths) == 2 and all(p.get("class") == "hollow" for p in paths):
                pts = [
                    (round((x + a) / 2, 2), round((y + b) / 2, 2))
                    for (x, y), (a, b) in zip(pts, points(paths[0]), strict=True)
                ]
            counts[k] += 1
            starts.add((key, *pts[0]))
            if k == "branch_line":
                lines.append((key, *pts[-1], mid))
    for (_, y), ds in dots.items():
        for j, (x, mid, words) in enumerate(ds):
            for x2, m2, w in ds[:j]:
                if abs(x - x2) < 0.01:
                    examples.append(
                        ("stack" if w != words else "repeat", mid, m2, x, y)
                    )
    for key, x, y, mid in lines:
        if not (row := dots.get((key, y))):
            continue
        counts["ends across from a dot"] += 1
        if any(abs(x - z) < 0.01 for z, m, w in row):
            counts["arrive at dot"] += 1
        elif (key, x, y) in starts:
            counts["continue"] += 1
        else:
            examples.append(("loose", mid, x, y, [m for z, m, w in row]))
    return path.name[:-8], counts, examples


def main(folder):
    pages = sorted((folder / "pages").glob("*.json.gz"))
    tally = Counter()
    issues = defaultdict(list)
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        for k, c, notes in pool.map(scan, pages, chunksize=6):
            tally.update(c)
            for what, *args in notes:
                issues[what].append((k, *args))
    results = dict(files=len(pages), counts=tally, issues=issues)
    (folder / "meetings.json").write_text(
        json.dumps(results, indent=2, sort_keys=True) + "\n"
    )
    print(
        folder.name,
        len(pages),
        tally,
        {k: len(v) for k, v in issues.items()},
        flush=True,
    )


if __name__ == "__main__":
    for arg in sys.argv[1:]:
        main(Path(arg))
