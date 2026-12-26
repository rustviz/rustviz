"""Which borrow endings can be reached from the actual loan on the diagram?
Use two views. Follow the compiler event graph to reconstruct the ordinary
and checked arrivals. Independently follow the loan on the drawn edges.
Record every end position, including the undrawn cases, for review.
"""

from pathlib import Path
from collections import Counter, defaultdict
from concurrent.futures import ProcessPoolExecutor
import json, gzip, sys, os

sys.path.insert(0, str(Path(__file__).resolve().parent))
from end_inputs import Regions


def scan(file):
    p = json.load(gzip.open(file))
    c = p["checks"]
    marks = defaultdict(set)
    stats = Counter()
    out = []
    for mid, i in c["marks"]["elements"]:
        for b, h in c["marks"]["list"][i]["reason"]["parts"]:
            for z in h["causes"]:
                if "End" not in z["fact"]:
                    continue
                marks[b, z["fact"]["End"]].add(mid)
    by_body = {b["body"]: b for b in c["rustc"]}
    for w in c["witnesses"]:
        b = w["body"]
        m = by_body[b]
        real = Regions(m)
        checked = Regions(m, True)
        made = {i: n for n, i in w["issues"]}
        points = {q["loan"]: q["at"] for q in m["loans"]}
        prev = defaultdict(list)
        for e, (x, y) in enumerate(w["edges"]):
            prev[y].append((x, set(w["active"][e])))
        for j, r in enumerate(w["releases"]):
            ids = sorted(marks[b, j])
            point, loan = r["from"], r["loan"]
            seen = set()
            todo = [point]
            while todo:
                n = todo.pop()
                if n in seen:
                    continue
                seen.add(n)
                if n != made.get(loan):
                    todo.extend(x for x, live in prev[n] if loan in live)
            at = tuple(w["locations"][point])
            if loan not in points:
                label = "other origin"
            elif made.get(loan) == point:
                label = "issue"
            elif made.get(loan) not in seen:
                label = "no drawn path"
            else:
                label = "path"

            def status(g):
                states = g.active(at, frozenset([loan]))
                if not states:
                    return "outside"
                if not any(states):
                    return "absent"
                return "all" if all(states) else "some"

            how = (
                "hidden"
                if not ids
                else "arrow" if any(":arrow:" in x for x in ids) else "dot"
            )
            stats["releases"] += 1
            stats[label + " " + how] += 1
            if label not in ("no drawn path", "issue"):
                continue
            normal = status(real)
            analysis = status(checked)
            stats[f"{label} {how} normal {normal} checked {analysis}"] += 1
            out.append(
                dict(
                    body=b,
                    index=j,
                    loan=loan,
                    status=label,
                    marks=ids,
                    issue=points.get(loan),
                    at=at,
                    kind=how,
                    normal=normal,
                    checked=analysis,
                )
            )
    return stats, out


if __name__ == "__main__":
    for d in map(Path, sys.argv[1:]):
        files = sorted((d / "pages").glob("*.json.gz"))
        stats = Counter()
        cases = {}
        with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
            for f, (s, r) in zip(
                files, pool.map(scan, files, chunksize=7), strict=True
            ):
                stats.update(s)
                if r:
                    cases[f.name[:-8]] = r
        print(d, len(files), stats, flush=True)
        (d / "end-reach.json").write_text(
            json.dumps(dict(stats=stats, cases=cases), indent=1) + "\n"
        )
