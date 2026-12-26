"""Count ambiguous owner states at unconditionally entered drops."""

from pathlib import Path
import gzip, json, os, sys
from collections import Counter
from concurrent.futures import ProcessPoolExecutor


def inspect(path):
    c = json.load(gzip.open(path))["checks"]
    count = Counter()
    rows = []
    for w in c["witnesses"]:
        for i, r in enumerate(w["cleanup"]):
            if not r["owner"]:
                continue
            v = r["owner_inputs"]
            if not any(s["absent"] for s in v):
                continue
            count["owner absent"] += 1
            if r["ladder"] != "Always":
                continue
            count["always"] += 1
            partial = any(s["partial"] for s in v)
            count["partial" if partial else "whole"] += 1
            rows.append(
                (w["body"], i, r["owner"], r["frequency"], r["in_parts"], partial)
            )
    return count, rows


if __name__ == "__main__":
    for arg in sys.argv[1:]:
        d = Path(arg)
        names = json.load(open(d / "sources.json"))
        stats = Counter()
        cases = {}
        with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
            for k, (cnt, rows) in zip(
                names,
                pool.map(
                    inspect,
                    (d / "pages" / (k + ".json.gz") for k in names),
                    chunksize=9,
                ),
            ):
                stats.update(cnt)
                if rows:
                    cases[k] = rows
        (d / "owner-absent.json").write_text(
            json.dumps(dict(stats=stats, cases=cases), indent=1) + "\n"
        )
        print(d, len(cases), stats)
