"""Check for field 0 named as the entire tuple variant. Seeing an
event for a higher field proves that the variant has siblings even
without reading the type layout. This is a lower bound, so count all
first fields and all nested variants as well.
"""

import gzip, json, sys, os
from collections import Counter
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from payload_names import names


def sibling(body, place):
    return (body, place["local"], json.dumps(place["projection"][:-1], sort_keys=True))


def count(f):
    p = json.load(gzip.open(f))
    c = p["checks"]
    many = set()
    declared = set()
    for body in c["rustc"]:
        for e in body["events"]:
            for variant in e.get("variants") or []:
                if variant["arity"] > 1:
                    input = e["input"]
                    prefix = input["projection"] + [{"downcast": variant["index"]}]
                    declared.add(
                        (
                            body["body"],
                            input["local"],
                            json.dumps(prefix, sort_keys=True),
                        )
                    )
            q = e.get("place")
            if not q:
                continue
            path = q["projection"]
            if (
                len(path) >= 2
                and "downcast" in path[-2]
                and isinstance(path[-1], dict)
                and path[-1].get("field", 0) > 0
            ):
                many.add(sibling(body["body"], q))
    records = []
    ids = dict(c["marks"]["elements"])
    stats = Counter()
    for mid, items in p["claims"].items():
        b = c["marks"]["list"][ids[mid]]["body"]
        for n in names(items):
            q = n["place"]
            path = q["projection"]
            if "value inside" not in n["text"]:
                continue
            downs = [i for i, item in enumerate(path) if "downcast" in item]
            if not downs:
                continue
            if len(downs) > 1:
                stats["multiple variants"] += 1
            if downs[-1] > 0:
                stats["projected before variant"] += 1
            if len(path) != downs[-1] + 2 or path[-1] != {"field": 0}:
                continue
            stats["first field"] += 1
            if n["text"].startswith("the value inside "):
                stats["as whole"] += 1
                if sibling(b, q) in many:
                    stats["with known sibling"] += 1
                if sibling(b, q) in declared:
                    stats["declared multiple"] += 1
                if sibling(b, q) in many or sibling(b, q) in declared:
                    records.append((mid, n))
            elif n["text"].startswith("the field "):
                stats["explicit field"] += 1
    return stats, records


if __name__ == "__main__":
    for d in map(Path, sys.argv[1:]):
        stats = Counter()
        pages = {}
        files = sorted((d / "pages").glob("*.json.gz"))
        with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
            for f, (s, r) in zip(
                files, pool.map(count, files, chunksize=10), strict=True
            ):
                stats.update(s)
                if r:
                    pages[f.name[:-8]] = r
        print(d, len(files), len(pages), stats, flush=True)
        (d / "first-fields.json").write_text(
            json.dumps(dict(stats=stats, cases=pages), indent=1) + "\n"
        )
