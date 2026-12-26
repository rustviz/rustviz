"""Check each departure against the exact arrow for that operand.

A dot can have several contributors. Require the actual transfer and
its aliases, certainty, fork, linked claim and source bytes on both sides.
"""

import os, sys, gzip, json, argparse
from collections import Counter, defaultdict
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
from xml.etree.ElementTree import fromstring

sys.path.insert(0, str(Path(__file__).resolve().parent))
from arrow_sources import transfer_records
from fork_origins import edges_match


def compare(a, d):
    for name in ["transfer", "may", "when", "piece", "forks"]:
        if a[name] != d[name]:
            return name
    if not a["claims"] or not d["claims"]:
        return "missing claim"
    for c in a["claims"]:
        if not any(
            c["claim"] in [q["claim"], *q.get("also", [])]
            and (q.get("when"), bool(q.get("may")))
            == (c.get("when"), bool(c.get("may")))
            for q in d["claims"]
        ):
            return "claim"
    if not a["hover"] or not d["hover"]:
        return "missing hover"
    return None


def inspect(path):
    p = json.load(gzip.open(path))
    c = p["checks"]
    bodies = {b["body"]: b for b in c["rustc"]}
    arrows = []
    stats = Counter()
    dots = defaultdict(list)
    details = None
    for k, z in transfer_records(p):
        if k[1] == "Give":
            if z["arrow"]:
                arrows.append((k, z))
            else:
                dots[k].append(z)
    records = []
    for k, a in arrows:
        stats["arrows"] += 1
        if len(dots[k]) != 1:
            stats["missing or extra source"] += 1
            records.append([k, a, dots[k], "missing or extra source"])
            continue
        (d,) = dots[k]
        if details is None:
            details = {
                e.get("data-rv-id"): json.loads(e.get("data-rv-details"))["items"]
                for e in fromstring(p["timeline_panel"]).iter()
                if e.get("data-rv-details")
            }
        for t in (a, d):
            t["hover"] = [
                line
                for line, ids in zip(
                    details.get(t["mid"], []), c["bullets"][str(t["i"])]
                )
                if set(ids) & set(t["links"])
            ]
        errors = []
        conflict = compare(a, d)
        if conflict:
            errors.append(conflict)
        if a["may"]:
            stats["possible"] += 1
            if not a["forks"] or not all(
                edges_match(f, bodies[k[0]]["blocks"], "targets") for f in a["forks"]
            ):
                errors.append("fork evidence")
        if a["claims"] != d["claims"]:
            stats["different claim lists"] += 1
        if a["hover"] != d["hover"]:
            stats["different hover details"] += 1
        if errors:
            stats["errors"] += 1
        else:
            for name, value in [
                ("piece", [-1, -1]),
                ("may", not a["may"]),
                ("claims", []),
                ("hover", []),
                ("forks", [{}]),
                ("transfer", {}),
                ("when", "different"),
            ]:
                assert compare({**a, name: value}, d), name
                stats["rejected " + name] += 1
        if a["may"] or d["may"] or errors or a["claims"] != d["claims"]:
            records.append([k, a, d, errors])
    return stats, records


def run(d):
    keys = sorted(json.load(open(d / "sources.json")))
    out = {}
    totals = Counter()
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        for k, (counts, rows) in zip(
            keys,
            pool.map(
                inspect, (d / "pages" / (k + ".json.gz") for k in keys), chunksize=8
            ),
            strict=True,
        ):
            totals.update(counts)
            if rows:
                out[k] = rows
    (d / "transfer-proofs.json").write_text(
        json.dumps(dict(stats=totals, cases=out), indent=1) + "\n"
    )
    print(d, len(out), dict(totals), flush=True)
    return totals["errors"] + totals["missing or extra source"]


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directories", nargs="+", type=Path)
    parser.add_argument("--baseline", action="store_true")
    args = parser.parse_args()
    errors = sum(map(run, args.directories))
    if errors and not args.baseline:
        raise SystemExit(f"{errors} differences")
