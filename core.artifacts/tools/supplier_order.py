from pathlib import Path
import gzip, json, os, sys
from collections import Counter, defaultdict
from concurrent.futures import ProcessPoolExecutor


def inspect(path):
    c = json.load(gzip.open(path))["checks"]
    counts = Counter()
    records = []
    for mid, i in c["marks"]["elements"]:
        mark = c["marks"]["list"][i]
        if mark["kind"] != "Dot":
            continue
        writers = defaultdict(list)
        for b, part in mark["reason"]["parts"]:
            for z in part["causes"]:
                if "Store" not in z["data"].get("Event", {}).get("what", {}):
                    continue
                k = (b, json.dumps(z["fact"]), z.get("jump"))
                writers[k].append(z)
        for (b, k, j), reasons in writers.items():
            points = {r.get("supplier", r["at"]) for r in reasons}
            counts["stores"] += 1
            if len(points) > 1:
                counts["many"] += 1
                counts["inputs"] += len(points)
                counts["many with other store"] += int(len(writers) > 1)
                records.append((mid, b, k, j, sorted(points), len(writers)))
    return counts, records


if __name__ == "__main__":
    for arg in sys.argv[1:]:
        root = Path(arg)
        names = json.load(open(root / "sources.json"))
        stats = Counter()
        cases = {}
        with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
            jobs = (root / "pages" / (k + ".json.gz") for k in names)
            for k, (count, rec) in zip(names, pool.map(inspect, jobs, chunksize=7)):
                stats.update(count)
                if rec:
                    cases[k] = rec
        (root / "order-suppliers.json").write_text(
            json.dumps(dict(stats=stats, cases=cases), indent=1) + "\n"
        )
        print(root, len(cases), stats)
