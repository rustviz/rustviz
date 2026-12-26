"""Count transfers with both ends at one slot, recording every mark."""
from pathlib import Path
import sys, gzip, json, os
from collections import Counter
from concurrent.futures import ProcessPoolExecutor


def one(f):
    p = json.load(gzip.open(f))
    c = p["checks"]
    result = []
    count = Counter()
    for mid, i in c["marks"]["elements"]:
        m = c["marks"]["list"][i]
        for b, part in m["reason"]["parts"]:
            for z in part["causes"]:
                e = z["data"].get("Event", {})
                event = e.get("what", {})
                g = event.get("Transfer", {}).get("Give")
                if not g:
                    continue
                fr = g["from"]["at"]
                to = g["to"]["at"]
                if any(not isinstance(s, dict) or "Column" not in s for s in [fr, to]):
                    continue
                (a, x), (d, y) = fr["Column"], to["Column"]
                count[g["method"]] += 1
                if a != d:
                    continue
                count["self " + g["method"]] += 1
                result.append(
                    (
                        mid,
                        b,
                        x,
                        y,
                        g["method"],
                        e["may"],
                        z.get("piece"),
                        g["from"]["value"]["text"],
                        g["to"]["value"],
                    )
                )
    return count, result


if __name__ == "__main__":
    for root in map(Path, sys.argv[1:]):
        stats = Counter()
        pages = {}
        with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
            files = sorted((root / "pages").glob("*gz"))
            for f, (s, rr) in zip(
                files, pool.map(one, files, chunksize=9), strict=True
            ):
                stats.update(s)
                if rr:
                    pages[f.stem[:-5]] = rr
        print(root.name, len(pages), stats)
        (root / "identity.json").write_text(
            json.dumps(dict(stats=stats, pages=pages), indent=1) + "\n"
        )
