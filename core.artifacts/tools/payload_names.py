"""Count spoken names that fail to identify the owner of a variant.
Use the MIR local and the prefix just before the last downcast as
the owner. Do not count the first unnamed field against the downcast
itself. Both normally share one spoken name.
Pass --indices to group by the place up to and including a constant
position. This also counts the array elements outside enum payloads.
"""

from collections import Counter, defaultdict
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import json, gzip, sys, os


def names(x):
    if isinstance(x, list):
        for z in x:
            yield from names(z)
    if isinstance(x, dict):
        if x.get("place") and isinstance(x.get("text"), str):
            yield x
        else:
            for z in x.values():
                yield from names(z)


indices = "--indices" in sys.argv


def scan(file):
    p = json.load(gzip.open(file))
    c = p["checks"]
    stats = Counter()
    seen = defaultdict(lambda: defaultdict(list))
    total = Counter()
    ids = dict(c["marks"]["elements"])
    for mid, items in p["claims"].items():
        assert mid in ids
        m = c["marks"]["list"][ids[mid]]
        for j, item in enumerate(items):
            for n in names(item):
                stats["name mentions"] += 1
                key = n["place"]
                text = n["text"]
                proj = key["projection"]
                tags = [
                    k
                    for k, v in enumerate(proj)
                    if isinstance(v, dict)
                    and ("constant_index" if indices else "downcast") in v
                ]
                if not tags:
                    continue
                if indices:
                    i = proj[tags[-1]]["constant_index"]
                    stats["from end" if i["from_end"] else "from start"] += 1
                    stop = tags[-1] + 1
                else:
                    stats["with variant"] += 1
                    if "value inside" not in text:
                        continue
                    stats["variant spoken"] += 1
                    stop = tags[-1]
                owner = (key["local"], json.dumps(proj[:stop], sort_keys=True))
                scoped = (m["body"], text)
                total[scoped] += 1
                seen[scoped][owner].append((mid, j, n.get("var"), key))
    rows = []
    stats["phrases"] = len(seen)
    for (b, text), group in seen.items():
        if len(group) == 1:
            continue
        stats["ambiguous phrases"] += 1
        if indices:
            positions = set()
            for local, path in group:
                parts = json.loads(path)
                for part in parts:
                    if "constant_index" in part:
                        part["constant_index"].pop("min_length")
                positions.add((local, json.dumps(parts, sort_keys=True)))
            stats[
                "different positions" if len(positions) > 1 else "minimum length only"
            ] += 1
        by_mark = Counter()
        by_sentence = Counter()
        for ids in group.values():
            by_mark.update(set(mid for mid, *_ in ids))
            by_sentence.update(set((mid, j) for mid, j, *_ in ids))
        stats["ambiguous mentions"] += total[b, text]
        stats["marks referring to several"] += sum(n > 1 for n in by_mark.values())
        stats["sentences referring to several"] += sum(
            n > 1 for n in by_sentence.values()
        )
        stats[
            (
                "ambiguity within local"
                if len(set(local for local, _ in group)) == 1
                else "several locals"
            )
        ] += 1
        rows.append(
            dict(
                body=b,
                text=text,
                owners=[
                    dict(local=local, projection=json.loads(path), marks=ids)
                    for (local, path), ids in group.items()
                ],
            )
        )
    return stats, rows


if __name__ == "__main__":
    for d in map(Path, (v for v in sys.argv[1:] if v != "--indices")):
        files = sorted((d / "pages").glob("*.json.gz"))
        stats = Counter()
        cases = {}
        with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
            for f, (s, r) in zip(
                files, pool.map(scan, files, chunksize=13), strict=True
            ):
                stats.update(s)
                if r:
                    cases[f.name[:-8]] = r
        print(d, len(files), len(cases), stats, flush=True)
        (d / ("index-names.json" if indices else "payload-names.json")).write_text(
            json.dumps(dict(stats=stats, cases=cases), indent=1) + "\n"
        )
