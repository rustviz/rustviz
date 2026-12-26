"""Check how many distinct dereference targets a header has to name."""

import argparse, json, gzip, os
from collections import Counter
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
from xml.etree.ElementTree import fromstring


def inspect(path):
    p = json.load(gzip.open(path))
    stats = Counter()
    rows = []
    for mid, claims in p["claims"].items():
        group = []
        for j, q in enumerate(claims):
            claim = q["claim"]
            if not isinstance(claim, dict) or "Declared" not in claim:
                continue
            rule = claim["Declared"]["rule"]
            if not isinstance(rule, dict):
                continue
            if "ThroughDeref" in rule:
                d = rule["ThroughDeref"]
                group.extend(
                    (j, depth) for depth in [d["depth"], *d.get("further", [])]
                )
        if not group:
            continue
        i = dict(p["checks"]["marks"]["elements"])[mid]
        node = next(
            x
            for x in fromstring(p["timeline_panel"]).iter()
            if x.get("data-rv-id") == mid
        )
        items = json.loads(node.get("data-rv-details"))["items"]
        visible = []
        for j, depth in group:
            sentences = [
                items[b]["text"]
                for b, indices in enumerate(p["checks"]["bullets"][str(i)])
                if j in indices
            ]
            assert len(sentences) == 1
            if (j, depth) == next(entry for entry in group if entry[0] == j):
                visible.extend(sentences)
            stats["depth " + str(depth)] += 1
            stats["literal"] += sentences[0].startswith("*")
        stats["headers"] += 1
        stats["many"] += len(group) > 1
        stats["many beyond one"] += sum(depth > 1 for j, depth in group) > 1
        stats["duplicate"] += len(set(visible)) != len(visible)
        rows.append([mid, group, visible, [x["text"] for x in items]])
    return stats, rows


def run(d):
    names = json.load(open(d / "sources.json"))
    cases = {}
    stats = Counter()
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        for k, (count, rows) in zip(
            names,
            pool.map(
                inspect, (d / "pages" / (k + ".json.gz") for k in names), chunksize=7
            ),
            strict=True,
        ):
            stats.update(count)
            if rows:
                cases[k] = rows
    (d / "target-depths.json").write_text(
        json.dumps(dict(stats=stats, cases=cases), indent=1, ensure_ascii=False) + "\n"
    )
    print(d.name, len(cases), stats, flush=True)
    return stats["duplicate"] + stats["literal"]


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("directories", nargs="+", type=Path)
    cli.add_argument("--baseline", action="store_true")
    args = cli.parse_args()
    errors = sum(map(run, args.directories))
    if errors and not args.baseline:
        raise SystemExit(f"{errors} names to inspect")
