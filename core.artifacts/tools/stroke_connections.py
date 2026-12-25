"""Compare the open ends of claim-bearing polylines in a finished SVG.

Use the vertices of the actual pointer targets and the identity of the
column. Classify coincident ends by the number of lines meeting there
and by the evidence on either side. Include exits to the central line
in the census. Never infer continuity from text or row numbers alone.
"""

from collections import Counter, defaultdict
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import gzip, json, os, sys
from xml.etree import ElementTree as ET


def pairs(path):
    page = json.load(gzip.open(path))
    marks = page["checks"]["marks"]
    ids = dict(marks["elements"])
    incoming, outgoing = defaultdict(list), defaultdict(list)
    counts, cases = Counter(), []
    lines = {}
    for el in ET.fromstring(page["timeline_panel"]).iter():
        kind = el.get("data-rv-kind")
        if kind not in ("line", "branch_line"):
            continue
        mid = el.get("data-rv-id")
        m = marks["list"][ids[mid]]
        targets = [
            c.get("points").split()
            for c in el
            if c.get("points") and "transparent" in c.get("style", "")
        ]
        if not targets:
            assert not el.get("data-tooltip-text")
            counts["silent"] += 1
            continue
        (points,) = targets
        col = m["on"]["Column"]
        key = col["body"], col["hash"]
        incoming[key, points[-1]].append(mid)
        outgoing[key, points[0]].append(mid)
        _, part = m["reason"]["parts"][0]
        proof = part["causes"]
        pen = next(i.get("class") for i in el if i.get("class"))
        lines[mid] = dict(
            kind=kind,
            text=el.get("data-tooltip-text"),
            state=m["state"],
            data=proof[0]["data"],
            ink=(pen, el.get("opacity")),
            source=proof[0]["arms"],
            target=proof[-1]["arms"],
        )
        counts["interactive"] += 1

    def equal(i, j):
        a, b = lines[i], lines[j]
        return all(a[k] == b[k] for k in ("text", "state"))

    for k, ends in incoming.items():
        starts = outgoing.get(k, [])
        for i in ends:
            for j in starts:
                if i == j or not equal(i, j):
                    continue
                a, b = lines[i], lines[j]
                group = "same kind" if a["kind"] == b["kind"] else "base and branch"
                if a["data"] != b["data"]:
                    why = "different proof"
                elif a["ink"] != b["ink"]:
                    why = "different ink"
                elif max(len(ends), len(starts)) == 1:
                    why = "one to one"
                elif (
                    sum(equal(n, j) for n in ends)
                    == sum(equal(i, n) for n in starts)
                    == 1
                ):
                    why = "one equal at fork"
                else:
                    why = "several equal at fork"
                counts[group + "/" + why] += 1
                arms = a["target"] == b["source"]
                counts[group + ("/same arms" if arms else "/different arms")] += 1
                cases.append(
                    [
                        path.name[:-8],
                        i,
                        j,
                        group,
                        why,
                        k[-1],
                        ends,
                        starts,
                        a["target"],
                        b["source"],
                    ]
                )
    return counts, cases


def main(src, dest):
    paths = sorted((src / "pages").glob("*.json.gz"))
    counts, programs = Counter(), Counter()
    dest.mkdir(parents=True, exist_ok=True)
    with ProcessPoolExecutor(
        int(os.environ["STEVEDORE_THREADS"])
    ) as pool, gzip.GzipFile(dest / "connections.jsonl.gz", "wb", mtime=0) as f:
        for local, items in pool.map(pairs, paths, chunksize=4):
            counts.update(local)
            programs.update(local.keys())
            for item in items:
                f.write((json.dumps(item, ensure_ascii=False) + "\n").encode())
    result = {k: [n, programs[k]] for k, n in sorted(counts.items())}
    print(src.name, result)
    (dest / "connections.json").write_text(json.dumps(result, indent=2) + "\n")


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))
