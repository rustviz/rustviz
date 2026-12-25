"""Check every site for each applicable damage. Keep preexisting findings."""
from collections import Counter
from concurrent.futures import ProcessPoolExecutor
from functools import partial
from pathlib import Path
import gzip
import json
import os
import re
import sys

sys.path.insert(0, str(Path(__file__).parent))
from check import inspect


def run(binary, root, out, suite, *names):
    os.environ["RV_ALL_DAMAGE"] = "1"
    sources = json.loads((root / "sources.json").read_text())
    if not names:
        listing = Path("rustviz-lib/tests/page/damage.rs").read_text()
        subset = listing.split("pub const PROGRAMS:")[1].split("];")[0]
        names = [n.replace("/", "__") for n in re.findall('"([^"]+)"', subset)]
    jobs = [(binary, root, [(n, sources[n])], True) for n in names]
    counts = Counter()
    misses = []
    rows = []
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        for item, in pool.map(partial(inspect, suite=suite), jobs):
            name = item["name"]
            for rule, what, spot, ok in item["trials"]:
                counts[what] += 1
                if not ok:
                    misses.append((name, rule, what, spot))
            rows.append(item)
    assert len(rows) == len(names)
    data = dict(counts=counts, misses=misses, rows=rows)
    out.write_bytes(gzip.compress(json.dumps(data).encode(), mtime=0))
    print(suite, len(rows), counts.total(), "trials", len(misses), "missed")
    print(Counter(item[1] for item in misses))
    assert counts and not misses


if __name__ == "__main__":
    run(*map(Path, sys.argv[1:4]), *sys.argv[4:])
