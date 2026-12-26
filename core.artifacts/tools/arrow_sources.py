"""Join arrows to transfer facts at their endpoints, independently of row,
identifier spelling and event order. Check all the supplied facts including
those in a longer list. Keep unmatched endpoints in the count.
"""

import json, sys, gzip, os, argparse
from pathlib import Path
from concurrent.futures import ProcessPoolExecutor
from collections import Counter, defaultdict
from xml.etree.ElementTree import fromstring


def transfer_records(page):
    c = page["checks"]
    for mid, i in c["marks"]["elements"]:
        m = c["marks"]["list"][i]
        if m["kind"] not in ("Arrow", "Dot"):
            continue
        for j, (body, part) in enumerate(m["reason"]["parts"]):
            for n, z in enumerate(part["causes"]):
                ev = z["data"].get("Event", {})
                transfer = ev.get("what", {}).get("Transfer")
                if not transfer:
                    continue
                kind = next(iter(transfer))
                fact = json.dumps(z["fact"], sort_keys=True)
                k = (body, kind, fact, z["at"], z.get("jump"), z.get("way"))
                claim_ids = [x for x, s in enumerate(c["steps"][str(i)]) if [j, n] in s]
                yield k, dict(
                    mid=mid,
                    i=i,
                    arrow=m["kind"] == "Arrow",
                    kind=kind,
                    transfer=transfer,
                    may=ev.get("may"),
                    when=ev.get("when"),
                    piece=z.get("piece"),
                    forks=z.get("forks"),
                    claims=[page["claims"][mid][x] for x in claim_ids],
                    ids=[j, n],
                    links=claim_ids,
                )


def compare(arrow, dot):
    return [
        f
        for f in ("transfer", "may", "when", "piece", "forks", "claims")
        if arrow[f] != dot[f]
    ]


def inspect(file):
    page = json.load(gzip.open(file))
    stats = Counter()
    records = []
    arrows = []
    dots = defaultdict(list)
    for k, x in transfer_records(page):
        if x["arrow"]:
            arrows.append((k, x))
        else:
            dots[k].append(x)
    for k, a in arrows:
        kind = a["kind"]
        stats[kind + " arrows"] += 1
        if not dots[k]:
            stats[kind + " no dot"] += 1
            continue
        stats[kind + " paired"] += 1
        for d in dots[k]:
            stats[kind + " pairs"] += 1
            errors = compare(a, d)
            for e in errors:
                stats[kind + " differs " + e] += 1
            if errors or a["may"] or len(dots[k]) > 1:
                records.append(dict(key=k, arrow=a, dot=d, diff=errors))
    return stats, records


def run(d):
    keys = sorted(json.load(open(d / "sources.json")))
    stats = Counter()
    cases = {}
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        for k, (s, r) in zip(
            keys,
            pool.map(
                inspect, (d / "pages" / (k + ".json.gz") for k in keys), chunksize=8
            ),
            strict=True,
        ):
            stats.update(s)
            if r:
                cases[k] = r
    (d / "arrow-sources.json").write_text(
        json.dumps(dict(stats=stats, cases=cases), indent=1) + "\n"
    )
    print(d.name, len(keys), dict(stats), flush=True)
    return sum(n for k, n in stats.items() if "differs" in k)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--baseline", action="store_true")
    parser.add_argument("directories", nargs="+", type=Path)
    args = parser.parse_args()
    errors = sum(map(run, args.directories))
    if errors and not args.baseline:
        raise SystemExit(f"{errors} differences")
